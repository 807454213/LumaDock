// Compatibility entry for tools that start resources/app by its manifest.
// The Windows release itself starts LumaDock.exe directly.
const { spawn } = require('node:child_process')
const path = require('node:path')
const root = path.resolve(__dirname, '../..')
const args = process.argv.slice(2).filter(s => ['--icons', '--bar', '--check-install'].includes(s))
const child = spawn(path.join(root, 'LumaDock.exe'), args, { cwd: root, stdio: 'inherit' })
child.once('error', error => { console.error(error.message); process.exitCode = 1 })
child.once('exit', code => { process.exitCode = code ?? 1 })
