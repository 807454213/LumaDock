// Build and validation entry for the Windows executable. All toolchain
// changes are local to this child process, never machine-wide PATH edits.
const fs = require('node:fs')
const path = require('node:path')
const { execFileSync } = require('node:child_process')
const { pack, helpers, releaseEnvironment } = require('./pack-desktop.cjs')
const root = path.resolve(__dirname, '..')
const fromRoot = (...parts) => path.join(root, ...parts)
const exists = name => fs.existsSync(fromRoot(name))

function toolchain() {
  const sdk = fromRoot('checks', 'sdk')
  if (!process.env.CARGO && fs.existsSync(path.join(sdk, 'rust/bin/cargo.exe'))) {
    process.env.CARGO_HOME = path.join(sdk, 'cargo')
    const bins = ['mingw64/bin', 'rust/lib/rustlib/x86_64-pc-windows-gnu/bin/self-contained', 'rust/bin']
    process.env.PATH = [...bins.map(dir => path.join(sdk, dir)), process.env.PATH].join(path.delimiter)
  }
  const cargo = process.env.CARGO || 'cargo.exe'
  const version = run('rustc.exe', ['-vV'], true)
  const host = version.match(/^host: (.+)$/m)?.[1]?.trim()
  if (!/^x86_64-pc-windows-(gnu|msvc)$/.test(host)) throw Error('需要 64 位 Windows Rust 工具链')
  const common = ['--manifest-path', 'desktop-gdi/Cargo.toml', '--locked']
  const metadata = JSON.parse(run(cargo, ['metadata', '--format-version', '1', '--filter-platform', host, ...common], true))
  const binary = metadata.packages.find(dep => dep.name === 'luma-desktop')
  if (binary.version !== require('../package.json').version) throw Error('Cargo.toml 和 package.json 版本不同')
  function compile(action, args) {
    const target = path.join(metadata.target_directory, args.includes('--release') ? 'release' : 'debug')
    const production = args.includes('--release') && !args.includes('verification')
    run(cargo, [action, ...common, ...args], false, production ? releaseEnvironment(metadata) : process.env)
    return path.join(target, 'LumaDock.exe')
  }
  return { metadata, compile }
}

function run(file, args, capture = false, env = process.env) {
  return execFileSync(file, args, {
    cwd: root, windowsHide: true, env, encoding: 'utf8', maxBuffer: 25 * 1024 * 1024,
    stdio: capture ? ['ignore', 'pipe', 'inherit'] : 'inherit',
  })
}
function powershell(script, ...args) {
  return run('powershell.exe', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'scripts/' + script, ...args])
}

async function main() {
  if (process.platform !== 'win32' || process.arch !== 'x64') throw Error('需要 x64 Windows 和 64 位 Node.js')
  const [command, ...options] = process.argv.slice(2)
  const { metadata, compile } = toolchain()
  if (command === 'test') {
    const system = options.includes('--system')
    if (system && !exists('native/Controls.exe')) powershell('build-native.ps1')
    const selection = system ? ['--', '--ignored', 'system_readback']
      : options.includes('--online') ? ['--', '--ignored', '--skip', 'system_readback'] : []
    compile('test', ['--features', 'verification', ...selection])
    return
  }
  const packing = command === 'pack'
  const publicBuild = options.includes('--public')
  if (packing || helpers.some(n => !exists('native/' + n + '.exe'))) powershell('build-native.ps1')
  if (command === 'start') {
    run(compile('build', []), options.filter(x => ['--bar', '--icons'].includes(x)))
    return
  }
  if (command === 'smoke' || command === 'benchmark') {
    const debug = options.includes('--dev')
    const exe = compile('build', ['--features', 'verification', ...(debug ? [] : ['--release'])])
    const mode = command === 'smoke' ? 'smoke' : options.includes('--drag') ? 'drag' : options.includes('--dock') ? 'dock' : 'desktop'
    powershell('measure-desktop.ps1', '-Mode', mode,
      '-ExePath', exe, ...(options.includes('--flat') ? ['-Flat'] : []),
      ...(options.includes('--warp') ? ['-Warp'] : []), ...(options.includes('--music') ? ['-Music'] : []), ...(options.includes('--compat') ? ['-Compat'] : []))
    return
  }
  if (!packing && command !== 'build') throw Error('未知的桌面构建命令')
  const exe = compile('build', ['--release', '--no-default-features'])
  return pack({ exe, metadata, publicBuild, zip: packing })
}

if (require.main === module) main().catch(e => { console.error(e.message); process.exitCode = 1 })
