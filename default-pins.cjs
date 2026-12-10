const fs = require('node:fs')
const path = require('node:path')

const win = process.env.SystemRoot || process.env.WINDIR
const defaults = [
  ['文件资源管理器', 'explorer.exe'],
  ['记事本', 'System32/notepad.exe'],
  ['计算器', 'System32/calc.exe'],
  ['画图', 'System32/mspaint.exe'],
  ['终端', 'System32/cmd.exe'],
  ['任务管理器', 'System32/Taskmgr.exe'],
]
  .map(([name, file]) => ({ name, path: path.join(win, file), args: [] }))
  .filter(pin => fs.existsSync(pin.path))

module.exports = fs.existsSync(path.join(__dirname, 'personal.json'))
  ? require('./personal.json')
  : defaults
