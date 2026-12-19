//! Network scans may wait for OS consent. Requests for the same list join
//! the in-flight operation and never hold up the volume transport.
use super::*;
#[derive(Default)]
pub(super) struct Networks {
    pending: HashMap<Helper, Vec<Reply>>,
    seen: HashMap<Helper, HashMap<String, Value>>,
    ble: Option<Instant>,
}
fn fail(msg: &str) -> Value {
    json!({"items":[],"error":msg})
}
fn explain(code: &str) -> String {
    match code {
        "access-denied" => "Windows 拒绝了网络访问。请检查无线网络与位置权限。",
        "no-adapter" | "no-interface" => "没有可用的无线网卡。",
        "service-stopped" => "Windows 无线网络服务未启动。",
        "password-required" => "请输入网络密码。",
        "not-connected" => "该网络已断开。",
        "connect-timeout" => "连接超时，请确认信号和密码后重试。",
        "disconnect-timeout" => "断开超时，请刷新查看当前网络。",
        "id-required" => "请选择要切换的网络。",
        "operation-failed" => "操作未完成，请刷新后重试。",
        "radio-off" => "请先打开无线开关。",
        "not-found" => "列表已经变化，请刷新后重试。",
        "invalid-password" => "请检查 Wi-Fi 密码。",
        "timeout" => "等待连接超时，请刷新确认当前状态。",
        "unsupported" => "此设备暂不支持直接连接。",
        _ => {
            return code
                .strip_prefix("wlan-")
                .map(|s| format!("无线网卡返回错误 {s}"))
                .unwrap_or_else(|| code.into())
        }
    }
    .into()
}
fn sort_results(h: Helper, mut v: Value) -> Value {
    let Some(items) = v["items"].as_array_mut() else {
        return fail("设备助手暂时没有响应，请刷新重试。");
    };
    items.retain(|i| i["id"].is_string() && i["name"].is_string());
    if h == Helper::Bluetooth {
        items.sort_by(|a, b| {
            (
                a["paired"] != true,
                a["connected"] != true,
                string(&a["name"]),
            )
                .cmp(&(
                    b["paired"] != true,
                    b["connected"] != true,
                    string(&b["name"]),
                ))
        });
    } else {
        items.sort_by_key(|i| {
            (
                i["connected"] != true,
                i["saved"] != true,
                std::cmp::Reverse(i["signal"].as_i64().unwrap_or(0)),
            )
        });
    }
    let error = v["error"].as_str().filter(|s| !s.is_empty()).map(explain);
    json!({"items":v["items"].take(),"error":error})
}
impl App {
    pub(super) fn connections(&mut self, req: Reply, arg: &Value) {
        let h = if arg["mode"] == "wifi" {
            Helper::Wifi
        } else {
            Helper::Bluetooth
        };
        let action = string(&arg["action"]);
        let read = matches!(action, "scan" | "list");
        let mut data = json!({"action":action});
        let id = string(&arg["id"]);
        if !read {
            let cap = match action {
                "connect" => "canConnect",
                "disconnect" => "canDisconnect",
                "pair" => "canPair",
                _ => {
                    self.reply(req, fail("无法处理此操作。"));
                    return;
                }
            };
            if self.intercept(format!("{}:{action}", h.program())) {
                self.reply(req, fail("检查模式不会更改连接。"));
                return;
            }
            let Some(i) = self
                .devices
                .networks
                .seen
                .get(&h)
                .and_then(|items| items.get(id))
            else {
                self.reply(req, fail("列表已变化，请刷新后重试。"));
                return;
            };
            if h == Helper::Bluetooth && i[cap] != true {
                self.reply(req, fail("此设备不支持该操作。"));
                return;
            }
            if h == Helper::Wifi
                && (action == "pair" || action == "disconnect" && i["connected"] != true)
            {
                self.reply(req, fail("请重新选择网络。"));
                return;
            }
            data["id"] = json!(id);
            if !arg["password"].is_null() {
                if h != Helper::Wifi
                    || action != "connect"
                    || arg["password"]
                        .as_str()
                        .is_none_or(|s| s.encode_utf16().count() > 128)
                {
                    self.reply(req, fail("请检查密码格式。"));
                    return;
                }
                if arg["password"] != "" {
                    data["password"] = arg["password"].clone();
                }
            }
        }
        let networks = &mut self.devices.networks;
        if let Some(waiters) = networks.pending.get_mut(&h) {
            if read {
                waiters.push(req);
            } else {
                self.reply(req, fail("当前操作尚未完成，请稍后重试。"));
            }
            return;
        }
        networks.pending.insert(h, vec![req]);
        if h == Helper::Bluetooth
            && action == "pair"
            && id.starts_with("ble:")
            && networks.ble.is_none_or(|t| t.elapsed().as_secs() >= 45)
        {
            self.radio_request(h, json!({"action":"scan"}), Some(data));
        } else {
            self.radio_request(h, data, None);
        }
    }
    fn radio_request(&mut self, h: Helper, request: Value, after: Option<Value>) {
        let started = Instant::now();
        let scan = request["action"] == "scan";
        let ms = match string(&request["action"]) {
            "pair" => 105000,
            "scan" => 22000,
            "list" => 12000,
            _ => 32000,
        };
        self.ask(h, request.to_string(), ms, move |app, v| {
            let mut response = sort_results(h, v);
            let ok = response["error"].is_null();
            let networks = &mut app.devices.networks;
            let list = response["items"].as_array().unwrap();
            if h == Helper::Bluetooth && scan && ok {
                networks.ble = Some(started);
            }
            if ok || !list.is_empty() {
                networks.seen.insert(
                    h,
                    list.iter()
                        .map(|i| (string(&i["id"]).into(), i.clone()))
                        .collect(),
                );
            }
            if let Some(pair) = after.filter(|_| ok) {
                if list
                    .iter()
                    .any(|i| i["id"] == pair["id"] && i["canPair"] == true)
                    && networks
                        .pending
                        .get(&h)
                        .and_then(|v| v.first())
                        .is_some_and(|q| app.ui.panel.as_ref().is_some_and(|p| p.frame == q.frame))
                {
                    app.radio_request(h, pair, None);
                    return;
                }
                response["error"] = json!("设备已离开或已配对，请检查最新列表。");
            }
            for waiter in networks.pending.remove(&h).unwrap_or_default() {
                app.reply(waiter, response.clone());
            }
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn priority_and_errors() {
        let v = sort_results(
            Helper::Bluetooth,
            json!({"items":[{"id":"a","name":"1"},{"id":"b","name":"2","paired":true},{"unknown":1},{"id":"c","name":"3","connected":true,"paired":true}]}),
        );
        assert_eq!(v["items"].as_array().unwrap().len(), 3);
        assert_eq!(v["items"][0]["id"], "c");
        assert_eq!(v["items"][1]["id"], "b");
        assert!(explain("access-denied").contains("权限"));
    }
}
