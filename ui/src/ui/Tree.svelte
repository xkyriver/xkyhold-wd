<script lang="ts">
  // Browse the folders of the user folder. In "leave-out" mode every folder
  // starts ticked and unticking leaves it out; in "only" mode ticking adds
  // it to the folders to save. Reads through the engine, which never
  // follows symbolic links.
  import { api } from '../lib/api'
  import type { FolderInfo } from '../lib/api'
  import { t } from '../lib/i18n.svelte'
  import Icon from './Icon.svelte'

  let {
    mode,
    chosen,
    leftOut = [],
    covered,
    toggle,
    close,
  }: {
    mode: 'leave-out' | 'only'
    /** Paths relative to home: left out, or chosen, depending on the mode. */
    chosen: string[]
    /** In "only" mode: what is left out inside the chosen folders. */
    leftOut?: string[]
    /** The suggestion that already leaves a folder out, if one does. */
    covered: (f: FolderInfo) => string | null
    toggle: (path: string, on: boolean) => void
    close: () => void
  } = $props()

  let trail = $state<string[]>([])
  let items = $state<FolderInfo[] | null>(null)
  let failed = $state(false)

  const here = (name: string) => [...trail, name].join('/')
  // Windows names ignore case.
  const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase()
  const under = (path: string, folder: string) => path.toLowerCase().startsWith(`${folder}/`.toLowerCase())
  const isChosen = (name: string) => chosen.some((c) => same(c, here(name)))
  /** Inside a chosen folder everything is saved, except what was left out. */
  const inChosen = (f: FolderInfo) => mode === 'only' && chosen.some((c) => under(here(f.name), c))
  /** Shown ticked: it goes into the backup. */
  const ticked = (f: FolderInfo) =>
    f.always_out || covered(f)
      ? false
      : mode === 'leave-out'
        ? !isChosen(f.name)
        : isChosen(f.name) || (inChosen(f) && !leftOut.some((o) => same(o, here(f.name)) || under(here(f.name), o)))

  /** Only something inside it is chosen, or left out. */
  const partly = (f: FolderInfo) =>
    ticked(f) === (mode === 'leave-out') && !f.always_out && !covered(f) && chosen.some((c) => under(c, here(f.name)))

  $effect(() => {
    const path = trail.join('/')
    items = null
    failed = false
    let cancelled = false
    api.folders(path).then(
      (list) => {
        if (!cancelled) items = list
      },
      () => {
        if (!cancelled) failed = true
      },
    )
    return () => {
      cancelled = true
    }
  })

  function change(f: FolderInfo, on: boolean) {
    // leave-out mode: unticking adds to the list; only mode: ticking does.
    toggle(here(f.name), mode === 'leave-out' ? !on : on)
  }
</script>

<div class="tree stack">
  <p class="small muted">
    {mode === 'leave-out' ? t('Untick the folders you do not want in your backup.') : t('Tick the folders you want in your backup.')}
  </p>

  <nav class="crumbs small" aria-label={t('Folder')}>
    <button class="link" onclick={() => (trail = [])} disabled={trail.length === 0}>{t('User folder')}</button>
    {#each trail as name, i}
      <span aria-hidden="true">/</span>
      <button class="link" onclick={() => (trail = trail.slice(0, i + 1))} disabled={i === trail.length - 1}>{name}</button>
    {/each}
  </nav>

  {#if failed}
    <p class="small muted">{t('This folder could not be read.')}</p>
  {:else if items === null}
    <p class="small muted">{t('Loading…')}</p>
  {:else if items.length === 0}
    <p class="small muted">{t('No folders inside.')}</p>
  {:else}
    <ul class="list">
      {#each items as f (f.name)}
        <li>
          <label class="grow option">
            <input
              type="checkbox"
              checked={ticked(f)}
              indeterminate={partly(f)}
              disabled={f.always_out || !!covered(f) || !f.text_name || inChosen(f)}
              onchange={(e) => change(f, e.currentTarget.checked)}
            />
            <span class:out={!ticked(f) && !partly(f)}>{f.name}</span>
            {#if partly(f)}
              <span class="small muted">{t('part of it')}</span>
            {/if}
            {#if f.always_out}
              <span class="small muted">{t('always left out')}</span>
            {:else if covered(f)}
              <span class="small muted">{t('left out below, under “{name}”', { name: covered(f)! })}</span>
            {:else if f.mount}
              <span class="small muted">{t('another disk')}</span>
            {:else if f.cloud}
              <span class="small muted">{t('kept in the cloud')}</span>
            {/if}
            {#if mode === 'leave-out' && !ticked(f) && !f.always_out && !covered(f)}
              <span class="small muted">{f.cloud ? '· ' : ''}{t('left out')}</span>
            {/if}
          </label>
          {#if !f.always_out && !covered(f) && !f.mount && f.text_name && (mode === 'only' || ticked(f))}
            <button class="into" onclick={() => (trail = [...trail, f.name])} aria-label={t('Open {name}', { name: f.name })}>
              <Icon name="next" size={18} />
            </button>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}

  {#if mode === 'leave-out'}
    <p class="small muted">{t('Files already in earlier backups stay there until those backups are removed.')}</p>
  {/if}
  <div><button class="btn" onclick={close}>{t('Done')}</button></div>
</div>

<style>
  .tree {
    padding: 12px 14px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }

  .crumbs {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
  }

  .crumbs .link:disabled {
    color: var(--text);
    opacity: 1;
    font-weight: 600;
  }

  .option {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 0;
    font-size: 0.9375rem;
    font-weight: 500;
    cursor: pointer;
  }

  .option .small {
    font-weight: 400;
  }

  .into {
    display: flex;
    margin: -6px 0;
    padding: 6px;
    color: var(--text);
    background: none;
    border: 0;
    border-radius: var(--radius-sm);
    cursor: pointer;
  }

  .into:hover {
    background: var(--surface-2);
  }

  .into:focus-visible {
    outline: 2px solid var(--accent);
  }

  .out {
    color: var(--muted);
  }
</style>
