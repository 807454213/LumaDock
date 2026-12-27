// Optional Windows certificate-store signing. The private key never leaves the
// local key provider. /sha1 selects the certificate; both file digests and
// RFC 3161 timestamps use SHA-256.
const { execFileSync } = require('node:child_process')
const path = require('node:path')

function signer() {
  const id = process.env.LUMA_SIGN_CERT
  if (id === undefined) return null
  const exe = process.env.LUMA_SIGNTOOL
  if (!/^[0-9a-f]{40}$/i.test(id) || !exe || !path.isAbsolute(exe) || /["$\r\n]/.test(exe)) {
    throw Error('请指定代码签名证书指纹和 SignTool 的绝对路径')
  }
  const args = ['sign', '/sha1', id, '/fd', 'SHA256', '/tr', 'http://timestamp.digicert.com', '/td', 'SHA256']
  return {
    sign(files) {
      execFileSync(exe, [...args, ...files], { windowsHide: true, stdio: 'inherit' })
    },
    // Inno signs its uninstaller first, followed by the finished setup EXE.
    setup: ['--define=SignBuild', '--signtool=Luma=$q' + exe + '$q ' + args.join(' ') + ' $f'],
  }
}
module.exports = { signer }
