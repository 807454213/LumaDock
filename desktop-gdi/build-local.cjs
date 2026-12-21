// Build the standalone GDI+ variant with the repository's path mapping,
// license handling and package checks. Never install, upload or overwrite.
const path = require('node:path')
const fs = require('node:fs')
const { execFileSync } = require('node:child_process')
const { pack, helpers, releaseEnvironment } = require('../scripts/pack-desktop.cjs')
const root = path.dirname(__dirname)
const cargo = process.env.CARGO || 'cargo.exe'
const common = ['--manifest-path', path.join(__dirname, 'Cargo.toml'), '--locked', '--offline']

async function main() {
  for (const h of helpers) {
    if (!fs.existsSync(path.join(root, 'native', h + '.exe'))) {
      throw new Error('缺少兼容文件，先在项目根目录运行 npm.cmd run native')
    }
  }
  const opts = { cwd: root, windowsHide: true, encoding: 'utf8' }
  const host = execFileSync('rustc.exe', ['-vV'], opts).match(/^host: (.+)$/m)?.[1]?.trim()
  if (!/^x86_64-pc-windows-(gnu|msvc)$/.test(host)) throw Error('需要 Windows x64 Rust 工具链')
  const meta = JSON.parse(execFileSync(cargo,
    ['metadata', ...common, '--format-version', '1', '--filter-platform', host],
    { ...opts, maxBuffer: 32 * 1024 * 1024 }))
  if (meta.packages.find(p => p.name === 'luma-desktop')?.version !== require('../package.json').version) {
    throw new Error('版本与本地资源不一致')
  }
  execFileSync(cargo, ['build', '--release', ...common], {
    ...opts, env: releaseEnvironment(meta), stdio: 'inherit'
  })
  const exe = path.join(meta.target_directory, 'release', 'LumaDock.exe')
  const dir = await pack({exe, metadata: meta, publicBuild: false, zip: false})
  execFileSync(path.join(dir, 'LumaDock.exe'), ['--check-install'], {...opts, stdio: 'inherit'})
}
main().catch(e => {console.error(e.message);process.exitCode = 1})
