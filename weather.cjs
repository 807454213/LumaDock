const FORECAST = 'https://api.open-meteo.com/v1/forecast'
const ARCHIVE = 'https://archive-api.open-meteo.com/v1/archive'
const SEARCH = 'https://geocoding-api.open-meteo.com/v1/search'

function validCity(city) {
  return !!city && typeof city.name === 'string' && city.name.length > 0 && city.name.length <= 150 &&
    Number.isFinite(city.lat) && Math.abs(city.lat) <= 90 && Number.isFinite(city.lon) && Math.abs(city.lon) <= 180
}

function dateInZone(now, zone) {
  return new Intl.DateTimeFormat('sv-SE', { timeZone: zone || 'UTC', year:'numeric', month:'2-digit', day:'2-digit' }).format(now)
}

function create(request = fetch) {
  const cache = new Map()
  async function get(base, params, ttl) {
    const url = base + '?' + new URLSearchParams(params)
    const saved = cache.get(url)
    if (saved && saved.until > Date.now()) return saved.response
    const response = (async () => {
      const r = await request(url, { signal: AbortSignal.timeout(11000) })
      if (!r.ok) throw Error('天气服务暂时不可用')
      return r.json()
    })()
    if (cache.size >= 80) cache.delete(cache.keys().next().value)
    cache.set(url, { response, until:Date.now() + ttl })
    try { return await response } catch (error) { cache.delete(url); throw error }
  }
  async function search(query) {
    if (typeof query !== 'string' || !query.trim() || query.length > 80) return []
    const data = await get(SEARCH, {name:query.trim(),count:8,language:'zh'}, 86400000)
    return (data.results || []).map(r => ({
      name:r.name, region:[r.admin1,r.country].filter(v=>v && v !== r.name).join(' · '),
      lat:r.latitude, lon:r.longitude, zone:r.timezone || 'UTC',
    })).filter(validCity)
  }
  async function dailyData(city, archiveDate) {
    const fields = ['weather_code','temperature_2m_min','temperature_2m_max','precipitation_sum']
    if (!archiveDate) fields.push('precipitation_probability_max')
    const interval = archiveDate ? { start_date:archiveDate, end_date:archiveDate } : { past_days:7, forecast_days:16 }
    const data = await get(archiveDate ? ARCHIVE : FORECAST, {
      latitude:city.lat, longitude:city.lon, timezone:city.zone || 'UTC', daily:fields.join(','), ...interval,
    }, archiveDate ? 86400000 : 900000)
    return data.daily
  }

  function reading(daily, date) {
    const i = daily?.time?.indexOf(date) ?? -1
    if (i < 0 || ![daily.temperature_2m_min?.[i],daily.temperature_2m_max?.[i]].every(Number.isFinite)) return null
    return {
      code:daily.weather_code?.[i], min:daily.temperature_2m_min[i], max:daily.temperature_2m_max[i],
      rain:daily.precipitation_sum?.[i], probability:daily.precipitation_probability_max?.[i],
    }
  }

  async function week(city, now = new Date()) {
    if (!validCity(city)) throw Error('请选择天气城市')
    const start = Date.parse(dateInZone(now, city.zone))
    const daily = await dailyData(city)
    return Array.from({length:7}, (_, index) => {
      const date = new Date(start + index * 86400000).toISOString().slice(0,10)
      return { date, weather:reading(daily, date) }
    })
  }


  async function day(city, date, now = new Date()) {
    if (!validCity(city) || typeof date !== 'string' || !/^\d{4}-\d{2}-\d{2}$/.test(date)) throw Error('日期或城市无效')
    const ts = Date.parse(date)
    if (!Number.isFinite(ts) || new Date(ts).toISOString().slice(0,10) !== date) throw Error('无效日期')
    const offset = (ts - Date.parse(dateInZone(now, city.zone))) / 86400000
    if (offset > 15) return { message:'预报覆盖当地今天起的 16 天。' }
    if (date < '1940-01-01') return { message:'历史天气资料从 1940 年开始。' }
    const archive = offset < -7
    const weather = reading(await dailyData(city, archive ? date : null), date)
    if (!weather) return {message:'所选日期暂无天气资料。'}
    return { kind:archive ? '历史天气' : offset < 0 ? '近期天气' : '天气预报', ...weather }
  }
  return { search, day, week }
}
module.exports = { create, validCity }
