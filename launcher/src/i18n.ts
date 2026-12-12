import { extraLocales, zhCNExtra } from './locales/extra'
import { zhCN } from './locales/zh-CN'
import type { Language } from './types'

/** Autonyms for the "follow system" choice, in every language the launcher ships. */
const AUTO_LABELS: Record<string, string> = {
  en: 'Follow system',
  'zh-CN': '跟随系统',
  'zh-TW': '跟隨系統',
  es: 'Seguir el sistema',
  'pt-BR': 'Seguir o sistema',
  fr: 'Suivre le système',
  de: 'Systemeinstellung',
  ru: 'Как в системе',
  it: 'Segui il sistema',
  pl: 'Zgodnie z systemem',
  tr: 'Sistemi takip et',
  ko: '시스템 설정 따르기'
}

/** Map the OS/browser UI language to a locale the launcher ships. */
export function resolveLanguage(): Language {
  const list = (navigator.languages && navigator.languages.length ? navigator.languages : [navigator.language]) as readonly string[]
  for (const raw of list) {
    const tag = String(raw || '').toLowerCase()
    if (tag.startsWith('zh')) return tag.includes('tw') || tag.includes('hk') || tag.includes('mo') ? 'zh-TW' : 'zh-CN'
    if (tag.startsWith('es')) return 'es'
    if (tag.startsWith('pt')) return 'pt-BR'
    if (tag.startsWith('fr')) return 'fr'
    if (tag.startsWith('de')) return 'de'
    if (tag.startsWith('ru')) return 'ru'
    if (tag.startsWith('it')) return 'it'
    if (tag.startsWith('pl')) return 'pl'
    if (tag.startsWith('tr')) return 'tr'
    if (tag.startsWith('ko')) return 'ko'
    return 'en'
  }
  return 'en'
}

function autoLabel(): string {
  return AUTO_LABELS[resolveLanguage()] ?? AUTO_LABELS.en
}
export const LAUNCHER_LANGUAGES: readonly [Language, string][] = [
  ['auto', autoLabel()],
  ['en', 'English'],
  ['zh-CN', '简体中文'],
  ['zh-TW', '繁體中文'],
  ['es', 'Español'],
  ['pt-BR', 'Português (Brasil)'],
  ['fr', 'Français'],
  ['de', 'Deutsch'],
  ['ru', 'Русский'],
  ['it', 'Italiano'],
  ['pl', 'Polski'],
  ['tr', 'Türkçe'],
  ['ko', '한국어'],
]

const SUPPORTED = new Set<string>(LAUNCHER_LANGUAGES.map(([code]) => code))
const ZH_CN_MERGED: Record<string, string> = { ...zhCN, ...zhCNExtra }

let language: Language = 'en'

export function setLanguage(value: unknown): Language {
  const stored = typeof value === 'string' && SUPPORTED.has(value) ? (value as Language) : 'en'
  language = stored === 'auto' ? resolveLanguage() : stored
  document.documentElement.lang = language
  return stored
}

export function getLanguage(): Language {
  return language
}

function lookup(source: string): string {
  if (language === 'en') return source
  if (language === 'zh-CN') {
    return Object.hasOwn(ZH_CN_MERGED, source) ? ZH_CN_MERGED[source] : source
  }
  const table = extraLocales[language]
  return table && Object.hasOwn(table, source) ? table[source] : source
}

/** Translates `source` into the active launcher language, falling back to English. */
export function t(source: string, ...args: (string | number)[]): string {
  const text = lookup(source)
  return args.length ? text.replace(/\{(\d+)\}/g, (key, index) => String(args[Number(index)] ?? key)) : text
}
