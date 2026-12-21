use super::super::live::wait;
use serde_json::{json, Value};
use windows::Networking::{
    Connectivity::NetworkInformation,
    NetworkOperators::{
        NetworkOperatorTetheringManager as Manager, TetheringCapability as Cap,
        TetheringOperationStatus as Status, TetheringOperationalState as State,
    },
};

fn unavailable(message: &str) -> Value {
    json!({"available":false,"enabled":null,"clients":0,"busy":false,"error":message})
}

pub fn run(line: &str) -> Value {
    match request(line) {
        Ok(v) => v,
        Err(e) if e.code() == windows::Win32::Foundation::E_ACCESSDENIED => {
            unavailable("Windows 未授权热点控制")
        }
        Err(_) => unavailable("热点暂不可用"),
    }
}

fn request(line: &str) -> windows::core::Result<Value> {
    let want = match line {
        "on" => Some(State::On),
        "off" => Some(State::Off),
        "status" => None,
        _ => return Ok(unavailable("无效的热点操作")),
    };
    let profile = match NetworkInformation::GetInternetConnectionProfile() {
        Ok(p) => p,
        Err(e) if e.code().is_ok() => return Ok(unavailable("请先连接网络")),
        Err(e) => return Err(e),
    };
    match Manager::GetTetheringCapabilityFromConnectionProfile(&profile)? {
        Cap::Enabled => (),
        reason => {
            return Ok(unavailable(match reason {
                Cap::DisabledByGroupPolicy => "系统策略已禁用热点",
                Cap::DisabledByHardwareLimitation => "无线网卡不支持热点",
                Cap::DisabledBySystemCapability => "Windows 未授权热点控制",
                Cap::DisabledByOperator => "运营商未允许共享",
                _ => "当前网络无法共享",
            }))
        }
    }
    let m = Manager::CreateFromConnectionProfile(&profile)?;
    let state = m.TetheringOperationalState()?;
    let mut error = None;
    if let Some(want) = want.filter(|s| *s != state && matches!(state, State::On | State::Off)) {
        let operation = if want == State::On {
            m.StartTetheringAsync()?
        } else {
            m.StopTetheringAsync()?
        };
        error = match wait(operation, 20) {
            Err(_) => Some("热点切换超时或失败"),
            Ok(r) => match r.Status()? {
                Status::Success => None,
                _ if m.TetheringOperationalState()? == want => None,
                reason => Some(match reason {
                    Status::EntitlementCheckFailure => "运营商未允许共享",
                    Status::WiFiDeviceOff => "请先打开 Wi-Fi",
                    Status::BluetoothDeviceOff => "请先打开蓝牙",
                    Status::OperationInProgress => "热点正在切换",
                    _ => "当前网络无法共享",
                }),
            },
        };
    }
    let state = m.TetheringOperationalState()?;
    if state == State::Unknown {
        return Ok(unavailable(error.unwrap_or("暂时无法读取热点")));
    }
    let busy = state == State::InTransition;
    let clients = if state == State::On {
        m.ClientCount()?
    } else {
        0
    };
    Ok(
        json!({"available":true,"enabled":(!busy).then_some(state==State::On),"busy":busy,"clients":clients,"error":error}),
    )
}
