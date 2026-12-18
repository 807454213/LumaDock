const path = require('node:path')
const { execFile } = require('node:child_process')
const { promisify } = require('node:util')
const { mergePaths } = require('./dock-model.cjs')
const execute = promisify(execFile)
const system32 = name => path.join(process.env.SystemRoot, 'System32', name)

function create({ shell, confirm, host, notify, error, intercept, now = Date.now,
  schedule = setTimeout, cancel = clearTimeout, run = execute }) {
  let timer, deadline = 0, recycling = false

  function stop() {
    if (timer) cancel(timer)
    timer = undefined
    deadline = 0
  }

  async function dispatch(action) {
    if (intercept('power:' + action)) return true
    if (action === 'lock') return host.request(action)
    if (action === 'sleep') {
      // A suspend call can block until wake. Leave the window observer responsive.
      await run(path.join(__dirname, 'native', 'WindowHost.exe'), ['--sleep'], { windowsHide: true })
      return true
    }
    await run(system32('shutdown.exe'), [action === 'restart' ? '/r' : '/s', '/t', '0'], { windowsHide: true })
    return true
  }

  function resume() {
    if (!deadline) return
    cancel(timer)
    const remaining = deadline - now()
    if (remaining <= 0) {
      stop()
      notify()
      error('电脑在计划时间未唤醒，已取消本次关机。')
      return
    }
    timer = schedule(async () => {
      const late = now() - deadline > 60000
      stop()
      notify()
      if (late) return error('已错过计划时间，本次关机已取消。')
      try { await dispatch('shutdown') } catch { error('Windows 未能执行定时关机。') }
    }, remaining)
  }

  async function power({ action, minutes } = {}) {
    if (action === 'cancel') {
      stop()
      notify()
      return true
    }
    if (action === 'schedule') {
      if (!Number.isInteger(minutes) || minutes < 1 || minutes > 1440) return false
      if (!await confirm('定时关机', minutes + ' 分钟后关机。请提前保存文件，退出或更新 Luma Dock 会取消计时。', '开始计时')) return false
      stop()
      deadline = now() + minutes * 60000
      // Shutdown with a positive Windows timeout also forces applications to exit.
      resume()
      notify()
      return true
    }
    if (!['shutdown', 'restart', 'sleep', 'lock'].includes(action)) return false
    if (action === 'shutdown' || action === 'restart') {
      const label = action === 'shutdown' ? '关机' : '重启'
      if (!await confirm('确定要' + label + '吗？', '请先保存正在编辑的文件。', label)) return false
    }
    try {
      if (!await dispatch(action)) throw Error()
      return true
    } catch {
      error('Windows 无法执行该操作，请检查系统权限或设备支持情况。')
      return false
    }
  }

  async function trash(action, files) {
    if (action === 'info') return host.request('trash-info')
    if (action === 'open') {
      if (!intercept('trash:open')) {
        try { await shell.openExternal('shell:RecycleBinFolder') }
        catch { error('无法打开系统回收站。') }
      }
      return
    }
    if (recycling) return
    recycling = true
    try {
      if (action === 'empty') {
        if (!await confirm('清空回收站？', '这将永久删除回收站里的所有项目，无法撤销。', '永久删除')) return
        if (!intercept('trash:empty')) await run(path.join(__dirname, 'native', 'WindowHost.exe'), ['--empty-trash'], { windowsHide: true })
      } else if (action === 'drop' && Array.isArray(files)) {
        const paths = mergePaths([], files)
        if (!paths.length || paths.some(p => path.win32.parse(p).root === p)) return
        const sample = paths.slice(0, 3).join('\n') + (paths.length > 3 ? '\n…' : '')
        if (!await confirm('将 ' + paths.length + ' 个项目移入回收站？', sample, '移入回收站')) return
        if (intercept('trash:drop')) return
        const failed = []
        for (const file of paths) {
          try { await shell.trashItem(file) } catch { failed.push(path.win32.basename(file)) }
        }
        if (failed.length) error('未能移入回收站的项目有 ' + failed.length + ' 个。\n' + failed.slice(0, 3).join('\n'))
      }
    } catch { error('未能完成回收站操作，请在系统回收站中检查。') }
    finally { recycling = false }
  }
  return { power, trash, resume, stop, get deadline() { return deadline } }
}

module.exports = { create }
