import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { runInNewContext } from 'node:vm'
import ts from 'typescript'
import { hdrSliderFields, icons, launchFields } from '../src/controls.ts'
import { LAUNCHER_LANGUAGES, setLanguage, t } from '../src/i18n.ts'
import { hasNativeDlssMfg, runtimePlan, vendor } from '../src/runtimePlan.ts'
import { launcherScript, statements } from './launcher-source.mjs'

registerHooks({
  resolve(specifier, context, next) {
    return next(/^(\.\/locales\/|\.\/(controls|ui|i18n)$)/.test(specifier) ? specifier + '.ts' : specifier, context)
  },
})
const { renderMods } = await import('../src/mods.ts')

function fixture() {
  return {
    folders: [{ path: 'mods', default: true }, { path: 'other', fromEnv: true }],
    mods: [
      { name: '<x>&.asi', enabled: true, path: 'mods/<x>&.asi', folder: 'mods', shadowed: true },
      { name: 'a.dll', enabled: true, path: 'other/a.dll', folder: 'other', conflict: true },
    ],
    warnings: ['<script>bad()</script>'],
    noMods: true,
    vise: { enabled: true, canToggle: false, pluginsDir: 'plugins', scriptsDir: 'scripts', watch: false,
      plugins: [{ name: 'vise-luau.asi', enabled: false }], scripts: [{ name: 'one.luau', enabled: true }] },
  }
}
const inputs = html => html.match(/<input[^>]*>/g) ?? []

test('Mods safely renders every language and keeps file actions tied to their original paths', async () => {
  globalThis.document = { documentElement: {} }
  for (const [language] of LAUNCHER_LANGUAGES.slice(1)) {
    await setLanguage(language)
    const html = renderMods(fixture(), 'other', false, false)
    assert.ok(html.includes(t('Native mods')))
    assert.ok(html.includes(t('Inactive')))
    assert.ok(html.includes(t('Live reload is off.')))
    assert.ok(html.includes('LARP_NO_MODS=1'))
    assert.doesNotMatch(html, /<x>|<script>/)
    assert.match(html, /&lt;x&gt;&amp;\.asi/)
    const switches = inputs(html)
    assert.equal(switches.length, 6)
    assert.deepEqual(switches.map(s => s.includes(' disabled')), [true, false, true, true, false, false])
    const key = switches[1].match(/data-mod="([^"]+)"/)[1]
    assert.deepEqual(JSON.parse(decodeURIComponent(key)), { kind: 'file', path: 'mods/<x>&.asi' })
  }
  await setLanguage('en')
})

test('busy state prevents changes but leaves browsing and refresh available', () => {
  const list = fixture()
  const html = renderMods(list, 'other', false, true)
  assert.ok(inputs(html).every(input => input.includes(' disabled')))
  for (const kind of ['default', 'extra', 'plugins', 'scripts']) assert.ok(html.includes('id="mods-open-' + kind + '"'))
  assert.match(html, /data-action="mods-clear" disabled/)
  assert.match(html, /data-action="mods-browse" disabled/)
  assert.match(html, /data-action="mods-refresh">/)
  assert.match(renderMods({ ...list, vise: null, mods: [] }, '', false, false), /No native mods found/)
})

const packages = ['agility', 'sdl', 'dlss', 'dlss-int8', 'dlss-rr', 'dlss-latewarp', 'streamline', 'mfg', 'fsr', 'xess']
  .map(id => ({ id, status: 'Verified' }))
const settings = { upscaler: 'default', generator: 'default', generation: 'off', int8: false, rr: 'off', unlocker: false, frameWarp: 'off' }
test('only recommend packages needed by the selected GPU and features', () => {
  const plan = (vendorId, overrides) => runtimePlan(packages, { vendorId }, { ...settings, ...overrides }).recommended.map(p => p.id)
  assert.deepEqual(plan(0x1002), ['agility', 'sdl', 'fsr'])
  assert.deepEqual(plan(0x1002, { upscaler: 'dlss', generator: 'dlss', generation: '2x', unlocker: true, frameWarp: 'on' }), ['agility', 'sdl', 'fsr'])
  assert.deepEqual(plan(0x8086, { upscaler: 'xess' }), ['agility', 'sdl', 'xess'])
  assert.deepEqual(plan(0x10de, { upscaler: 'off' }), ['agility', 'sdl'])
  assert.deepEqual(plan(0x10de, { rr: 'on', int8: true, frameWarp: 'on', generation: '3x', unlocker: true }),
    ['agility', 'sdl', 'dlss', 'dlss-int8', 'dlss-rr', 'dlss-latewarp', 'streamline', 'mfg'])
  assert.equal(vendor({ vendorId: 0x1002, gpu: 'NVIDIA' }), 'amd')
  assert.equal(vendor({ gpu: 'Intel Arc' }), 'intel')
  assert.equal(vendor(), 'unknown')
})
test('an installed package with a mismatched hash still needs repair', () => {
  const altered = packages.map(p => ({ ...p, status: p.id === 'fsr' ? 'Installed' : p.id === 'mfg' ? 'Missing' : p.status }))
  const plan = runtimePlan(altered, { vendorId: 0x1002 }, settings)
  assert.deepEqual(plan.pending.map(p => p.id), ['fsr'])
  assert.equal(plan.verified, 2)
})

test('hasNativeDlssMfg identifies RTX 50 / Blackwell GPUs without matching older RTX or other vendors', () => {
  assert.equal(hasNativeDlssMfg({ vendorId: 0x10de, arch: 'blackwell', gpu: 'NVIDIA GeForce RTX 5070 Ti' }), true)
  assert.equal(hasNativeDlssMfg({ vendorId: 0x10de, arch: 'blackwell', gpu: 'NVIDIA RTX PRO 6000 Blackwell Workstation Edition' }), true)
  assert.equal(hasNativeDlssMfg({ arch: 'blackwell' }), true)
  assert.equal(hasNativeDlssMfg({ vendorId: 0x10de, gpu: 'NVIDIA GeForce RTX 5050' }), true)
  assert.equal(hasNativeDlssMfg({ vendorId: 0x10de, gpu: 'NVIDIA GeForce RTX 5090 D' }), true)
  assert.equal(hasNativeDlssMfg({ vendorId: 0x10de, gpu: 'NVIDIA GeForce RTX 5070Ti' }), true)
  assert.equal(hasNativeDlssMfg({ vendorId: 0x10de, gpu: 'NVIDIA GeForce RTX 5090D' }), true)
  assert.equal(hasNativeDlssMfg({ vendorId: 0x10de, gpu: 'NVIDIA RTX PRO 6000 Blackwell' }), true)
  assert.equal(hasNativeDlssMfg({ vendorId: 0x10de, arch: 'ada', gpu: 'NVIDIA GeForce RTX 4090' }), false)
  assert.equal(hasNativeDlssMfg({ vendorId: 0x10de, gpu: 'NVIDIA RTX 5000 Ada Generation' }), false)
  assert.equal(hasNativeDlssMfg({ vendorId: 0x10de, gpu: 'NVIDIA Quadro RTX 5000' }), false)
  assert.equal(hasNativeDlssMfg({ vendorId: 0x10de, gpu: 'NVIDIA_Blackwell' }), false)
  assert.equal(hasNativeDlssMfg({ vendorId: 0x1002, arch: 'blackwell', gpu: 'AMD Radeon RX 7900 XTX' }), false)
  assert.equal(hasNativeDlssMfg({ vendorId: 0x8086, arch: 'blackwell', gpu: 'Intel Arc A770' }), false)
  assert.equal(hasNativeDlssMfg({ vendorId: 0x1414, arch: 'blackwell', gpu: 'Microsoft Basic Render Driver' }), false)
  assert.equal(hasNativeDlssMfg(undefined), false)
})

test('#1263 RTX 50 omits MFG-Unlocker from runtimePlan, disables custom DLL controls, and translates across all 13 catalogs', async () => {
  const rtx50 = { vendorId: 0x10de, arch: 'blackwell', gpu: 'NVIDIA GeForce RTX 5070 Ti' }
  const rtx40 = { vendorId: 0x10de, arch: 'ada', gpu: 'NVIDIA GeForce RTX 4080' }
  const withMissingMfg = packages.map(p => (p.id === 'mfg' ? { ...p, status: 'Missing' } : p))
  const dlssFg = { ...settings, upscaler: 'dlss', generator: 'dlss', generation: '2x', unlocker: true }

  const rtx50Plan = runtimePlan(withMissingMfg, rtx50, dlssFg)
  assert.deepEqual(rtx50Plan.recommended.map(p => p.id), ['agility', 'sdl', 'dlss', 'streamline'])
  assert.equal(rtx50Plan.pending.length, 0)
  assert.equal(rtx50Plan.verified, 4)

  const rtx40Plan = runtimePlan(withMissingMfg, rtx40, dlssFg)
  assert.deepEqual(rtx40Plan.recommended.map(p => p.id), ['agility', 'sdl', 'dlss', 'streamline', 'mfg'])
  assert.deepEqual(rtx40Plan.pending.map(p => p.id), ['mfg'])
  assert.equal(rtx40Plan.verified, 4)

  const names = ['isNvidiaGpu', 'hasNativeMfgGpu', 'getFieldDimState', 'isLaunchModified', 'renderLaunchFieldRow']
  const functions = statements.filter(node => ts.isFunctionDeclaration(node) && names.includes(node.name?.text))
  assert.equal(functions.length, names.length)
  const script = launcherScript(functions.map(node => node.getText().replace(/^export /, '')).join('\n'))
  const dllField = launchFields.find(f => f.key === 'mfgUnlocker')
  const buildState = hardware => {
    const state = {
      hardware,
      boot: { defaultLaunch: { useMfgUnlocker: true, mfgUnlocker: '' } },
      config: { launch: { useMfgUnlocker: true, mfgUnlocker: 'C:\\custom\\MFGUnlocker.dll' } },
      vendor,
      hasNativeDlssMfg,
      hdrSliderFields,
      t,
      esc: String,
      tx: (...args) => t(...args),
      icons,
      renderSwitch: () => '',
      settingValue: key => ({ upscaler: 'dlss', frame_generator: 'dlss', frame_generation: '2x' }[key] ?? 'default'),
    }
    runInNewContext(script, state)
    return state
  }

  const s50 = buildState(rtx50)
  assert.equal(s50.getFieldDimState('useMfgUnlocker').disabled, true)
  assert.equal(s50.getFieldDimState('mfgUnlocker').disabled, true)
  const row50 = s50.renderLaunchFieldRow(dllField)
  assert.ok(row50.includes('is-dimmed'))
  assert.match(row50, /data-revert-key="mfgUnlocker"[^>]* disabled>/)
  assert.match(row50, /id="path-mfgUnlocker"[^>]* disabled>/)
  assert.match(row50, /data-clear-path="mfgUnlocker"[^>]* disabled>/)
  assert.match(row50, /id="browse-mfgUnlocker"[^>]* disabled>/)

  const s40 = buildState(rtx40)
  assert.equal(s40.getFieldDimState('useMfgUnlocker').disabled, false)
  assert.equal(s40.getFieldDimState('mfgUnlocker').disabled, false)
  const row40 = s40.renderLaunchFieldRow(dllField)
  assert.ok(!row40.includes('is-dimmed'))
  assert.doesNotMatch(row40, /id="path-mfgUnlocker"[^>]* disabled/)
  assert.doesNotMatch(row40, /id="browse-mfgUnlocker"[^>]* disabled/)

  const messages = [
    'Not needed on this GPU',
    'Not needed on this GPU. Native DLSS Multi Frame Generation is already supported.',
    "RTX 50 needs Streamline for DLSS Frame Generation. Until it's installed, the game uses FSR.",
    'Reflex on',
    'DLSS Quality + DLSS FG 2× + Reflex',
  ]
  const locales = LAUNCHER_LANGUAGES.map(([code]) => code).filter(code => code !== 'auto' && code !== 'en')
  assert.equal(new Set(locales).size, 13)
  globalThis.document = { documentElement: {} }
  try {
    for (const code of locales) {
      const catalog = (await import('../src/locales/' + code + '.ts')).default
      await setLanguage(code, null)
      for (const message of messages) {
        assert.ok(catalog[message]?.trim(), code + ' missing ' + message)
        assert.equal(t(message), catalog[message], code + ' ' + message)
      }
    }
  } finally {
    await setLanguage('en', null)
  }
})
