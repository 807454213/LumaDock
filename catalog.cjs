const { readdir } = require('node:fs/promises')
const path = require('node:path')

const maintenance = /卸载|移除|帮助|使用说明|用户手册|检查更新|修复工具|后台下载程序|官方网站|安装向导|\b(?:uninst(?:all(?:er)?)?|remove|repair|setup|install(?:er|ation)?|help|manuals?|readme|documentation|pydoc|release\s*notes|user(?:['’]s)? guide|website|feedback|activate|deactivate)\b|^document$/i
const byName = new Intl.Collator('zh-CN', { numeric: true, sensitivity: 'base' })

exports.catalog = async function catalog() {
  const entries = new Map()
  // Prefer per-user links, then top-level links, when several entries share a name.
  for (const base of [process.env.APPDATA, process.env.ProgramData]) {
    if (!base || !path.isAbsolute(base)) continue
    const directories = [path.join(base, 'Microsoft', 'Windows', 'Start Menu', 'Programs')]
    for (const directory of directories) {
      let files
      try {
        files = await readdir(directory, { withFileTypes: true })
      } catch (error) {
        if (!['EACCES', 'EPERM', 'ENOENT', 'ENOTDIR'].includes(error.code)) throw error
        continue
      }
      for (const file of files) {
        if (file.isSymbolicLink()) continue
        const fullPath = path.join(directory, file.name)
        if (file.isDirectory()) {
          if (!/^startup$/i.test(file.name)) directories.push(fullPath)
          continue
        }
        if (!file.isFile() || !/\.lnk$/i.test(file.name)) continue
        const name = file.name.slice(0, -4).trim()
        if (!name || maintenance.test(name)) continue
        const key = name.normalize('NFKC').toLowerCase()
        if (!entries.has(key)) entries.set(key, { name, path: fullPath })
      }
    }
  }
  return [...entries.values()].sort((a, b) => byName.compare(a.name, b.name))
}
