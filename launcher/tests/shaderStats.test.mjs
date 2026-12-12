import assert from 'node:assert/strict'
import test from 'node:test'
import { registerHooks } from 'node:module'
import { setLanguage } from '../src/i18n.ts'

registerHooks({
  resolve(specifier, context, next) {
    return next(specifier.startsWith('./locales/') || specifier === './i18n' ? specifier + '.ts' : specifier, context)
  },
})
const { ShaderStats } = await import('../src/shaderStats.ts')

test('cold and warm runs process the same containers and count skips separately', () => {
  for (const [cached, translated] of [[0, 25753], [25753, 0]]) {
    const stats = new ShaderStats()
    stats.ingest('PROGRESS 25985/25985')
    const line = 'prepared     25753/25985 shaders (' + cached + ' cached, ' + translated + ' newly translated, 25753 pipelines, 232 skipped)'
    stats.ingest(line)
    stats.ingest(line)
    assert.equal(stats.done, 25985)
    assert.equal(stats.total, 25985)
    assert.equal(stats.pipelines, 25753)
    assert.equal(stats.skipped, 232)
    assert.ok(stats.summary(false).includes('Cached ' + cached.toLocaleString('en')))
    assert.ok(stats.summary(false).includes('Newly translated ' + translated.toLocaleString('en')))
  }
})

test('compatibility output reports translations and per-stage pipelines, not cache hits', () => {
  const stats = new ShaderStats()
  stats.ingest('containers   42 (7 duplicates skipped)')
  stats.ingest('programs     31 translated of 35 (540 IR instructions)')
  stats.ingest('DXIL         13 emitted of 15 vertex and pixel programs; 13 validated, 11 pipelines')
  stats.ingest('             5 emitted of 5 compute programs; 5 validated, 5 pipelines')
  assert.equal(stats.summary(false), 'Shader preparation finished · Translated 31 / 35 · Pipelines 16')
})

test('partial and interrupted runs retain progress without inventing counts', () => {
  const stats = new ShaderStats()
  stats.ingest('PROGRESS 2/5')
  assert.equal(stats.summary(false), 'Shader preparation incomplete · Processed 2 / 5')
  stats.ingest('PROGRESS 5/5')
  assert.equal(stats.summary(true), 'Shader preparation incomplete · Processed 5 / 5')
  assert.equal(new ShaderStats().summary(true), 'Shader preparation incomplete')
})

test('zero containers and explicit legacy counters keep their zeroes', () => {
  const stats = new ShaderStats()
  stats.ingest('PROGRESS 0/0')
  stats.ingest('prepared     0/0 shaders (no shader containers found)')
  assert.equal(stats.summary(false), 'Shader preparation finished · Processed 0 / 0')
  stats.ingest('cache hits=0 pipelines=0')
  assert.equal(stats.summary(false), 'Shader preparation finished · Processed 0 / 0 · Cached 0 · Pipelines 0')
})

test('a completed run follows the current language without reading the log again', async () => {
  globalThis.document = { documentElement: {} }
  const stats = new ShaderStats()
  stats.ingest('prepared 1000/1002 shaders (999 cached, 1 newly translated, 1000 pipelines, 2 skipped)')
  try {
    await setLanguage('zh-CN', null)
    assert.equal(stats.label, '已处理')
    assert.ok(stats.summary(false).startsWith('着色器准备完成 · 已处理 1,002 / 1,002'))
    assert.ok(stats.summary(false).endsWith('已跳过 2'))
    assert.ok(stats.summary(true).startsWith('着色器准备未完成'))
  } finally {
    await setLanguage('en', null)
  }
  assert.ok(stats.summary(false).startsWith('Shader preparation finished · Processed 1,002 / 1,002'))
})
