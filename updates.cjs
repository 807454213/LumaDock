const repo = '807454213/LumaDock'
const endpoint = 'https://api.github.com/repos/' + repo + '/releases/latest'
const releases = 'https://github.com/' + repo + '/releases'
const version = require('./package.json').version

function compare(a, b) {
  const other = b.split('.').map(Number)
  return a.split('.').map((n, i) => Number(n) - other[i]).find(Boolean) || 0
}

async function latest(request = fetch) {
  const response = await request(endpoint, {
    headers: { Accept: 'application/vnd.github+json', 'User-Agent': 'LumaDock/' + version },
    signal: AbortSignal.timeout(12000),
    redirect: 'error',
  })
  if (!response.ok) throw Error('GitHub HTTP ' + response.status)
  const release = await response.json()
  const tag = release?.tag_name
  if (release?.draft !== false || release.prerelease !== false ||
      typeof tag !== 'string' || !/^v\d{1,8}\.\d{1,8}\.\d{1,8}$/.test(tag)) {
    throw Error('Invalid stable release')
  }
  const latestVersion = tag.slice(1)
  const name = 'LumaDock-' + latestVersion + '-win-x64.zip'
  const ready = release.assets?.find(a => a.name === name && a.state === 'uploaded' && a.size > 0)
  // Never launch arbitrary URLs supplied by a release body or asset.
  return {
    version: latestVersion,
    digest: ready?.digest,
    size: ready?.size,
    page: releases + '/tag/' + tag,
    download: ready ? releases + '/download/' + tag + '/' + name : null,
  }
}

function create({ check = latest, enabled, notify, changed, lastNotified, current = version }) {
  const state = { current, available: null, checking: false, failed: false }
  let timer, pending, stopped = false
  function schedule(ms) {
    clearTimeout(timer)
    if (!stopped && enabled()) timer = setTimeout(() => run(), ms)
  }
  function run(manual = false) {
    if (stopped || (!manual && !enabled())) return
    if (pending) return pending
    clearTimeout(timer)
    state.checking = true
    changed()
    pending = Promise.resolve().then(check).then(result => {
      if (stopped || (!manual && !enabled())) return
      state.failed = false
      state.available = compare(result.version, current) > 0 ? result : null
      if (state.available && lastNotified !== result.version) {
        notify(result, manual)
        lastNotified = result.version
      }
      return result
    }).catch(() => { state.failed = true }).finally(() => {
      pending = null
      state.checking = false
      if (!stopped) {
        changed()
        schedule(state.failed ? 30 * 60000 : 6 * 3600000)
      }
    })
    return pending
  }
  return {
    state, run,
    start: () => schedule(15000),
    configure: () => schedule(1000),
    stop() { stopped = true; clearTimeout(timer) },
  }
}

module.exports = { create, latest, releases, compare }
