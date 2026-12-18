const { test } = require('node:test')
const assert = require('node:assert/strict')
const { spawnSync } = require('node:child_process')
const fs = require('node:fs')
const os = require('node:os')
const path = require('node:path')

test('native AppBar messages, mixer priority, error isolation, empty recycle bin and guarded notification shortcut',
  { skip: process.platform !== 'win32' }, t => {
    const compiler = ['Framework64', 'Framework'].map(dir =>
      path.join(process.env.SystemRoot, 'Microsoft.NET', dir, 'v4.0.30319', 'csc.exe')).find(p => fs.existsSync(p))
    assert.ok(compiler, 'C# compiler required')
    const scratch = fs.mkdtempSync(path.join(os.tmpdir(), 'luma-native-tests-'))
    t.after(() => fs.rmSync(scratch, { recursive: true, force: true }))
    const exe = path.join(scratch, 'NativeRegression.exe')
    const args = ['/nologo', '/warnaserror+', '/codepage:65001', '/reference:System.Web.Extensions.dll',
      '/main:NativeRegression', '/out:' + exe, ...['scripts/NativeRegression.cs', 'native/PipeConsole.cs',
      'native/Audio.cs', 'native/EndpointVolume.cs', 'native/AudioMixer.cs', 'native/AppBarWindow.cs', 'native/WindowHost.cs'].map(p => path.normalize(p))]
    for (const [command, argv] of [[compiler, args], [exe, []]]) {
      const result = spawnSync(command, argv, { cwd: path.resolve(__dirname, '..'), encoding: 'utf8', windowsHide: true, timeout: 30000 })
      assert.equal(result.status, 0, result.error?.message || result.stdout + result.stderr)
    }
  })
