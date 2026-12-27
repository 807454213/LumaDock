// Always build the installer from the exact public ZIP, never a live installation.
const fs = require('node:fs')
const path = require('node:path')
const { createHash } = require('node:crypto')
const { execFileSync } = require('node:child_process')
const { helpers, artworkLicenses, verify } = require('./pack-desktop.cjs')
const { version } = require('../package.json')
const { signer } = require('./code-sign.cjs')
const root = path.resolve(__dirname, '..')
const hash = file => createHash('sha256').update(fs.readFileSync(file)).digest('hex').toUpperCase()

function icon(file) {
  // ICO supports a PNG payload. Keep the same artwork as desktop-gdi/resources.rs.
  const png = fs.readFileSync(path.join(root, 'luma.png'))
  const header = Buffer.alloc(22)
  header.writeUInt16LE(1, 2)
  header.writeUInt16LE(1, 4)
  header[6] = png.readUInt32BE(16)
  header[7] = png.readUInt32BE(20)
  header.writeUInt16LE(1, 10)
  header.writeUInt16LE(32, 12)
  header.writeUInt32LE(png.length, 14)
  header.writeUInt32LE(header.length, 18)
  fs.writeFileSync(file, Buffer.concat([header, png]))
}

function checkContents(dir) {
  const wanted = [
    'LICENSE', '使用说明.md', 'LumaDock.exe', 'locales/en-US.pak', 'locales/zh-CN.pak',
    'resources/app/package.json', 'resources/app/main.cjs', 'resources/app/dist/index.html',
    ...helpers.map(h => 'resources/app/native/' + h + '.exe'),
    ...[...artworkLicenses, 'Rust-dependencies.txt'].map(l => 'resources/app/licenses/' + l),
  ]
  const files = fs.readdirSync(dir, { recursive: true }).filter(p => {
    const st = fs.lstatSync(path.join(dir, p))
    if (!st.isDirectory() && !st.isFile()) throw Error('不能打包链接')
    return st.isFile()
  }).map(p => p.replaceAll('\\', '/'))
  if (files.length !== wanted.length || files.some(p => !wanted.includes(p))) {
    throw Error('ZIP 文件与公开版清单不符，禁止将本地版打包分发')
  }
}

async function build(folder) {
  const name = 'LumaDock-' + version
  const zip = path.join(folder, name + '-win-x64.zip')
  const out = path.join(folder, name + '-Setup-x64.exe')
  if (fs.existsSync(out) || fs.existsSync(out + '.sha256')) throw Error('安装包已存在，请使用新的输出目录')
  if (fs.readFileSync(zip + '.sha256', 'utf8').trim().toUpperCase() !==
      hash(zip) + '  ' + path.basename(zip).toUpperCase()) throw Error('ZIP 校验失败')
  const work = fs.mkdtempSync(path.join(folder, '.setup-'))
  try {
    const payload = path.join(work, 'payload')
    execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command',
      "$ErrorActionPreference='Stop'; Add-Type -AssemblyName System.IO.Compression.FileSystem; " +
      '[IO.Compression.ZipFile]::ExtractToDirectory($env:LUMA_ZIP, $env:LUMA_PAYLOAD)'], {
      windowsHide: true, env: { ...process.env, LUMA_ZIP: zip, LUMA_PAYLOAD: payload },
    })
    checkContents(payload)
    await verify(payload, true)
    icon(path.join(work, 'luma.ico'))
    execFileSync(process.env.ISCC || 'ISCC.exe', ['--quiet', '--output-dir=' + work,
      ...(signer()?.setup ?? []),
      '--define=Stage=' + work, '--define=AppVer=' + version, path.join(__dirname, 'LumaDock.iss')], {
      windowsHide: true, stdio: 'inherit',
    })
    fs.copyFileSync(path.join(work, path.basename(out)), out, fs.constants.COPYFILE_EXCL)
    const digest = hash(out)
    fs.writeFileSync(out + '.sha256', digest + '  ' + path.basename(out) + '\n', { flag: 'wx' })
    console.log(out, fs.statSync(out).size, 'bytes\nSHA-256', digest)
  } finally {
    fs.rmSync(work, { recursive: true, force: true, maxRetries: 3 })
  }
}

if (require.main === module) {
  build(path.resolve(process.argv[2] || path.join(root, 'release', 'rust-' + version)))
    .catch(e => { console.error(e.message); process.exitCode = 1 })
}
