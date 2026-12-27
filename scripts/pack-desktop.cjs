const fs = require('node:fs')
const path = require('node:path')
const crypto = require('node:crypto')
const { execFileSync } = require('node:child_process')
const pkg = require('../package.json')
const { inspect } = require('../installer.cjs')
const { signer } = require('./code-sign.cjs')
const root = path.resolve(__dirname, '..')
const helpers = ['Audio', 'Bluetooth', 'Controls', 'Displays', 'Hotspot', 'Media', 'PowerMode', 'Updater', 'Wifi', 'WindowHost']

const artworkLicenses = ['ICON-SOURCES.md', 'RemixIcon-4.6.0.txt', 'SimpleIcons-11.15.0.md']

// Rust embeds panic locations even when release symbols are stripped. Map
// Cargo's actual registry roots (which may be outside CARGO_HOME) without
// disturbing compiler options or splitting paths which contain spaces.
function pathMaps(metadata) {
  const sources = new Set(metadata.packages.filter(p => p.source?.startsWith('registry+'))
    .map(p => path.dirname(path.dirname(p.manifest_path))))
  return [[root, 'LumaDock'], ...Array.from(sources, prefix => [prefix, 'third-party'])]
}

function releaseEnvironment(metadata, env = process.env) {
  const separator = '\x1f'
  const existing = env.CARGO_ENCODED_RUSTFLAGS ??
    (env.RUSTFLAGS ?? env.CARGO_BUILD_RUSTFLAGS ?? '').trim().split(/\s+/).join(separator)
  const flags = pathMaps(metadata).map(([from, to]) => `--remap-path-prefix=${from}=${to}`)
  return { ...env, CARGO_ENCODED_RUSTFLAGS: [existing, ...flags].filter(Boolean).join(separator) }
}

function checkBuildPaths(bytes, metadata) {
  for (const [dir] of pathMaps(metadata)) {
    for (const value of new Set([dir, dir.replaceAll('\\', '/')])) {
      if (bytes.includes(value) || bytes.includes(Buffer.from(value, 'utf16le'))) {
        throw Error('发行程序仍含本机编译目录。请使用桌面发行构建命令。')
      }
    }
  }
}

function hash(file) {
  return crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex').toUpperCase()
}

function licenses(dir, metadata) {
  fs.mkdirSync(dir, { recursive: true })
  const texts = new Map()
  for (const p of metadata.packages) {
    if (!p.source) continue
    const project = p.name.startsWith('winapi-') ? metadata.packages.find(item => item.name === 'winapi') : p
    const res = path.dirname(project.manifest_path)
    const files = fs.readdirSync(res).filter(f => /^(license|copying)(\.|-|$)/i.test(f) && fs.statSync(path.join(res, f)).isFile())
    const mit = files.find(f => /^license[-.]mit/i.test(f))
    const source = (mit && p.license.includes('MIT') ? [mit] : files).map(f => path.join(res, f))
    if (!source.length) throw Error('未找到依赖授权文本 ' + p.name)
    for (const file of source) {
      const text = fs.readFileSync(file, 'utf8').trim()
      const list = texts.get(text) ?? []
      list.push(p.name + ' ' + p.version)
      texts.set(text, list)
    }
  }
  fs.writeFileSync(path.join(dir, 'Rust-dependencies.txt'),
    Array.from(texts, ([text, names]) => names.sort().join(', ') + '\n\n' + text).join('\n\n-------\n\n') + '\n')
}

async function verify(dir, publicBuild) {
  const app = await inspect(dir, pkg.version)
  const meta = JSON.parse(fs.readFileSync(path.join(app, 'package.json'), 'utf8'))
  if (meta.runtime !== 'native-win32') throw Error('需要原生发行包')
  const exe = path.join(dir, 'LumaDock.exe')
  const bytes = fs.readFileSync(exe)
  for (const test of ['Page.captureScreenshot', 'isolated drag payloads', 'LUMA_BENCH_DIR', 'LUMA_SWITCH_TEST']) {
    if (bytes.includes(test)) throw Error('发行版含有验证入口 ' + test)
  }
  const all = fs.readdirSync(dir, { recursive: true })
  const required = [...artworkLicenses.map(name => 'resources/app/licenses/' + name),
    'resources/app/licenses/Rust-dependencies.txt', 'LICENSE', '使用说明.md', 'locales/zh-CN.pak',
    ...helpers.map(name => 'resources/app/native/' + name + '.exe')]
  for (const f of required) if (!fs.statSync(path.join(dir, f)).size) throw Error('文件为空 ' + f)
  if (publicBuild && all.some(name => /(^|[\\/])(personal(-icons|\.json)|dock\.json|node_modules|checks|\.env|.*\.pfx|.*\.pem)([\\/]|$)/i.test(name))) {
    throw Error('公共包存在本地文件')
  }
  if (all.some(name => /(^|[\\/])(WebView2Loader\.dll|electron\.exe|chrome_.*|.*\.asar|node\.exe|.*\.pdb|.*\.map)$/i.test(name))) {
    throw Error('发行目录含多余的运行时或调试文件')
  }
  for (const name of ['zh-CN', 'en-US']) {
    const lang = JSON.parse(fs.readFileSync(path.join(dir, 'locales', name + '.pak'), 'utf8'))
    for (const key of ['title', 'other', 'missing']) if (!lang[key]) throw Error('语言包不完整')
  }
  if (all.some(f => /\.js$|\.css$/i.test(f))) throw Error('原生包不应包含网页前端')
  execFileSync(exe, ['--check-install'], { cwd: dir, timeout: 15000, windowsHide: true })
  return all.filter(f => fs.statSync(path.join(dir, f)).isFile())
}

async function zipAndTest(dir, publicBuild, files) {
  // Use precisely the filenames recognized by older in-app updaters.
  const zip = path.join(path.dirname(dir), 'LumaDock-' + pkg.version + '-win-x64.zip')
  execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command',
    "$ErrorActionPreference='Stop'; Add-Type -AssemblyName System.IO.Compression.FileSystem; " +
    '[IO.Compression.ZipFile]::CreateFromDirectory($env:LUMA_SOURCE, $env:LUMA_ZIP)'], {
    windowsHide: true, env: { ...process.env, LUMA_SOURCE: dir, LUMA_ZIP: zip },
  })
  const checks = path.join(root, 'checks')
  fs.mkdirSync(checks, { recursive: true })
  const test = fs.mkdtempSync(path.join(checks, 'extract-'))
  fs.copyFileSync(zip, path.join(test, 'release.zip'))
  fs.copyFileSync(path.join(root, 'native', 'Updater.exe'), path.join(test, 'Updater.exe'))
  execFileSync(path.join(test, 'Updater.exe'), ['extract'], { cwd: test, timeout: 60000, windowsHide: true })
  const extraction = path.join(test, 'new')
  const restored = await verify(extraction, publicBuild)
  if (restored.length !== files.length) throw Error('解压后文件数量不符')
  for (const f of files) if (hash(path.join(dir, f)) !== hash(path.join(extraction, f))) throw Error('解压校验失败 ' + f)
  const digest = hash(zip)
  fs.writeFileSync(zip + '.sha256', digest + '  ' + path.basename(zip) + '\n')
  console.log('旧更新器解压、清单检查和逐文件校验通过', files.length, 'files')
  console.log(zip, fs.statSync(zip).size, 'bytes')
  console.log('SHA-256', digest)
  return zip
}

async function pack({ exe, metadata, publicBuild = true, zip = true }) {
  const output = path.join(root, 'release')
  fs.mkdirSync(output, { recursive: true })
  checkBuildPaths(fs.readFileSync(exe), metadata)
  // A previous build might be somebody's active installation. Never overwrite it.
  const name = 'rust-' + pkg.version + (publicBuild ? '' : '-local')
  const parent = path.join(output, name)
  const folder = fs.existsSync(parent) ? fs.mkdtempSync(parent + '-') : parent
  const dir = path.join(folder, 'LumaDock')
  const app = path.join(dir, 'resources', 'app')
  fs.mkdirSync(path.join(app, 'native'), { recursive: true })
  fs.mkdirSync(path.join(dir, 'locales'), { recursive: true })
  fs.copyFileSync(exe, path.join(dir, 'LumaDock.exe'))
  for (const language of ['en-US', 'zh-CN']) {
    fs.copyFileSync(path.join(root, 'desktop-gdi/locales', language + '.json'), path.join(dir, 'locales', language + '.pak'))
  }
  fs.copyFileSync(path.join(root, 'LICENSE'), path.join(dir, 'LICENSE'))
  fs.copyFileSync(path.join(root, 'docs/usage.md'), path.join(dir, '使用说明.md'))
  for (const name of helpers) {
    fs.copyFileSync(path.join(root, 'native', name + '.exe'), path.join(app, 'native', name + '.exe'))
  }
  // v0.17.5 installers require these two compatibility files. The app does not load them.
  fs.mkdirSync(path.join(app, 'dist'), { recursive: true })
  fs.copyFileSync(path.join(root, 'desktop-gdi/help.html'), path.join(app, 'dist', 'index.html'))
  fs.copyFileSync(path.join(root, 'desktop-gdi/launcher.cjs'), path.join(app, 'main.cjs'))
  fs.writeFileSync(path.join(app, 'package.json'), JSON.stringify({
    name: pkg.name, version: pkg.version, main: 'main.cjs', runtime: 'native-win32', license: pkg.license, private: true,
  }, null, 2) + '\n')
  if (!publicBuild && fs.existsSync(path.join(root, 'personal.json'))) {
    const pins = require('../personal.json').map(pin => ({ ...pin, icon: path.basename(pin.icon || '') }))
    for (const { icon } of pins) if (icon) fs.cpSync(path.join(root, 'personal-icons', icon), path.join(app, 'personal-icons', icon))
    fs.writeFileSync(path.join(app, 'personal.json'), JSON.stringify(pins, null, 2))
  }
  const notices = path.join(app, 'licenses')
  licenses(notices, metadata)
  for (const name of artworkLicenses) {
    fs.copyFileSync(path.join(root, 'licenses', name), path.join(notices, name))
  }
  if (publicBuild) {
    signer()?.sign([path.join(dir, 'LumaDock.exe'),
      ...helpers.map(name => path.join(app, 'native', name + '.exe'))])
  }
  const files = await verify(dir, publicBuild)
  console.log('Windows x64', path.join(dir, 'LumaDock.exe'))
  if (zip) await zipAndTest(dir, publicBuild, files)
  return dir
}

module.exports = { pack, verify, helpers, artworkLicenses, releaseEnvironment, checkBuildPaths }
