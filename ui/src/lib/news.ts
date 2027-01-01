// What's new, newest first: only what people notice, in short sentences and
// both languages. A version that only fixes things has no entry here, so it
// says nothing after the update; it is in CHANGELOG.md. The same as in
// XkyHold; scripts/check-news.mjs checks it.

import type { Lang } from './i18n.svelte'

export interface News {
  version: string
  /** DD/MM/YYYY */
  date: string
  items: Record<Lang, string>[]
}

export const NEWS: News[] = [
  {
    version: '1.1.0',
    date: '01/01/2027',
    items: [
      {
        en: '“What’s new”, in Settings, lists what each version brought.',
        'pt-PT': '“Novidades”, nas Definições, mostra o que cada versão trouxe.',
      },
      {
        en: '“Sign out of Google” is at the bottom of Settings, in sight.',
        'pt-PT': '“Terminar sessão da Google” está à vista, no fundo das Definições.',
      },
      {
        en: '“About”, in Settings, says who makes the app and has its links.',
        'pt-PT': '“Sobre”, nas Definições, diz quem faz a app e tem as ligações dela.',
      },
    ],
  },
  {
    version: '1.0.8',
    date: '26/12/2026',
    items: [
      {
        en: 'The top of the window shows the first letter of your Google account. The address is one click away.',
        'pt-PT': 'O topo da janela mostra a primeira letra da tua conta Google. O endereço está a um clique.',
      },
    ],
  },
  {
    version: '1.0.7',
    date: '26/12/2026',
    items: [
      {
        en: 'XkyHold-wd tells you when a new version is out.',
        'pt-PT': 'O XkyHold-wd avisa-te quando sai uma versão nova.',
      },
    ],
  },
  {
    version: '1.0.6',
    date: '26/12/2026',
    items: [
      {
        en: '“Change account…” moves to another Google account.',
        'pt-PT': '“Mudar de conta…” passa para outra conta Google.',
      },
      {
        en: 'Report a problem by email. You see everything it has before you send it.',
        'pt-PT': 'Reportar um problema por email. Vês tudo o que leva antes de o enviares.',
      },
    ],
  },
  {
    version: '1.0.5',
    date: '26/12/2026',
    items: [
      {
        en: 'Home says first how your files are.',
        'pt-PT': 'O Início diz primeiro como estão os teus ficheiros.',
      },
      {
        en: 'The app opens faster, and Restore lists the backups by month.',
        'pt-PT': 'A app abre mais depressa e o Restaurar mostra as cópias por mês.',
      },
    ],
  },
  {
    version: '1.0.4',
    date: '26/12/2026',
    items: [
      {
        en: 'Settings is one short list, with what each thing is set to.',
        'pt-PT': 'As Definições são uma lista curta, com o valor de cada coisa à vista.',
      },
    ],
  },
  {
    version: '1.0.1',
    date: '24/12/2026',
    items: [
      {
        en: '“What to save” has one rule: ticked goes into the backup, unticked stays out.',
        'pt-PT': '“O que guardar” tem uma regra só: com visto vai para a cópia, sem visto fica de fora.',
      },
    ],
  },
]

/** The last version whose news this computer showed. */
const SEEN_KEY = 'xkyhold-wd.newsSeen'

/** Is `a` a higher version than `b`? Both are x.y.z. */
export function higher(a: string, b: string): boolean {
  const [x, y] = [a, b].map((v) => v.split('.').map(Number))
  for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return x[i] > y[i]
  return false
}

type Store = Pick<Storage, 'getItem' | 'setItem'>

/**
 * What came out since the last version used on this computer; nothing for
 * someone new. `configured`: a backup was set up here before this window opened.
 */
export function unseenNews(running: string, configured: boolean, news = NEWS, kept?: Store): News[] {
  try {
    const store = kept ?? localStorage
    const seen = store.getItem(SEEN_KEY)
    if (seen && /^\d+\.\d+\.\d+$/.test(seen)) return news.filter((n) => higher(n.version, seen))
    // Used before, with no version kept: only this one, never the whole list.
    const current = configured ? news.filter((n) => n.version === running) : []
    if (current.length === 0) store.setItem(SEEN_KEY, running)
    return current
  } catch {
    // no storage: it would show every time
    return []
  }
}

export function markNewsSeen(running: string, kept?: Store): void {
  try {
    (kept ?? localStorage).setItem(SEEN_KEY, running)
  } catch {
    // the notice shows again
  }
}
