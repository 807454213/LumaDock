const crypto = require('node:crypto')
const { execFileSync } = require('node:child_process')
const fs = require('node:fs')
const path = require('node:path')

const src = path.resolve(__dirname, '..')
const pkg = require('../package.json')

// Tests can inspect the exact runtime manifest without running the packager.
const files = [
  'package.json',
  'settings-links.json',
  'bar-layout.json',
  'folder-shortcuts.json',
  'bar-style.json',
  'island-themes.json',
  'main.cjs',
  'prefs-store.cjs',
  'quick-panel.cjs',
  'dock-apps.cjs',
  'passthrough.cjs',
  'state.cjs',
  'dock-model.cjs',
  'utilities.cjs',
  'startup.cjs',
  'updates.cjs',
  'weather.cjs',
  'installer.cjs',
  'update-download.cjs',
  'native/Updater.exe',
  'preload.cjs',
  'host.cjs',
  'workspace.cjs',
  'smoke.cjs',
  'dist',
  'default-pins.cjs',
  'luma.png',
  'LICENSE-liquid-glass',
  'licenses',
  'devices.cjs',
  'connections.cjs',
  'hardware.cjs',
  'hotspot.cjs',
  'media.cjs',
  'island-art.cjs',
  'native/Media.exe',
  'native/Hotspot.exe',
  'native/WindowHost.exe',
  'native/Controls.exe',
  'native/Wifi.exe',
  'native/Bluetooth.exe',
  'native/Audio.exe',
  'native/Displays.exe',
  'native/PowerMode.exe',
]

function pack() {
  const isPublic = process.argv.includes('--public')
  const makeZip = process.argv.includes('--zip')

  const outName = isPublic ? `LumaDock-${pkg.version}-public` : `LumaDock-${pkg.version}`
  const out = path.join(src, 'release', outName)
  const dst = path.join(out, 'resources', 'app')

  if (isPublic && fs.existsSync(out)) {
    fs.rmSync(out, { recursive: true, force: true })
  }
  fs.mkdirSync(dst, { recursive: true })
  fs.cpSync(path.dirname(require('electron')), out, {
    recursive: true,
    filter: s => path.basename(s) !== 'default_app.asar',
  })

  // Keep runtime notices separate from the project's own license.
  fs.renameSync(path.join(out, 'LICENSE'), path.join(out, 'LICENSE-electron'))
  fs.copyFileSync(path.join(src, 'LICENSE'), path.join(out, 'LICENSE'))
  for (const dep of [
    'react',
    'react-dom',
    'scheduler',
    '@ui-sdk/core',
    '@ui-sdk/react',
    'tailwindcss',
    'lucide-react',
  ]) {
    const dir = path.join(src, 'node_modules', dep)
    const name = dep.replace('/', '-') + '-' + require(path.join(dir, 'package.json')).version
    fs.cpSync(path.join(dir, 'LICENSE'), path.join(dst, 'licenses', name + '.txt'))
  }

  fs.renameSync(path.join(out, 'electron.exe'), path.join(out, 'LumaDock.exe'))

  for (const f of files) {
    fs.cpSync(path.join(src, f), path.join(dst, f), { recursive: true })
  }

  if (!isPublic && fs.existsSync(path.join(src, 'personal.json'))) {
    const pins = require('../personal.json').map(p => ({ ...p, icon: path.basename(p.icon || '') }))
    for (const { icon } of pins) {
      if (icon) {
        fs.cpSync(path.join(src, 'personal-icons', icon), path.join(dst, 'personal-icons', icon))
      }
    }
    fs.writeFileSync(path.join(dst, 'personal.json'), JSON.stringify(pins, null, 2))
  } else if (fs.existsSync(path.join(dst, 'personal.json'))) {
    throw Error('打包目录包含旧的个人配置，请使用新的输出目录。')
  }

  fs.copyFileSync(path.join(src, 'docs', 'usage.md'), path.join(out, '使用说明.md'))
  console.log(path.join(out, 'LumaDock.exe'))

  if (makeZip) {
    const zipName = `LumaDock-${pkg.version}-win-x64.zip`
    const zipPath = path.join(src, 'release', zipName)
    if (fs.existsSync(zipPath)) fs.unlinkSync(zipPath)
    execFileSync(
      'powershell',
      [
        '-NoProfile',
        '-ExecutionPolicy',
        'Bypass',
        '-Command',
        `Compress-Archive -Path '${out.replace(/'/g, "''")}\\*' -DestinationPath '${zipPath.replace(/'/g, "''")}' -CompressionLevel Optimal`,
      ],
      { stdio: 'inherit' },
    )
    const hash = crypto.createHash('sha256').update(fs.readFileSync(zipPath)).digest('hex').toUpperCase()
    const shaPath = zipPath + '.sha256'
    fs.writeFileSync(shaPath, `${hash}  ${zipName}\n`, 'utf8')
    console.log(zipPath)
    console.log(shaPath)
  }
}

module.exports = { files }
if (require.main === module) pack()
