import { zhCN } from './locales/zh-CN'
import type { Language } from './types'

let language: Language = 'en'

export function setLanguage(value: unknown): Language {
  language = value === 'zh-CN' ? 'zh-CN' : 'en'
  document.documentElement.lang = language
  return language
}

export function getLanguage(): Language {
  return language
}

/** The original English string is the fallback when there is no translation. */
export function t(source: string, ...args: (string | number)[]): string {
  const text = language === 'zh-CN' && Object.hasOwn(zhCN, source) ? zhCN[source] : source
  return args.length ? text.replace(/\{(\d+)\}/g, (key, index) => String(args[Number(index)] ?? key)) : text
}
