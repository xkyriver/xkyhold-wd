<script lang="ts">
  // What goes into the backup (PLAN.md 4.6): the whole user folder by
  // default, or chosen folders; folders, suggestions and patterns to leave
  // out. Links, junctions and mount points are never followed.
  import { onMount, untrack } from 'svelte'
  import { api, on } from '../lib/api'
  import type { FolderInfo, Unsaved, What } from '../lib/api'
  import { formatBytes } from '../lib/format'
  import { t } from '../lib/i18n.svelte'
  import Icon from './Icon.svelte'
  import Row from './Row.svelte'
  import Tree from './Tree.svelte'

  let {
    what,
    change,
    incomplete = $bindable(false),
    fresh = false,
  }: {
    what: What
    change: (what: What) => void
    /** "Only some folders" with none chosen yet: not a choice to save. */
    incomplete?: boolean
    /** A first backup being set up: nothing chosen on the old screen. */
    fresh?: boolean
  } = $props()

  // One rule for the whole screen: ticked goes into the backup. What is
  // stored stays the other way round (`presets` are the ones left out).
  const LABELS: Record<string, string> = {
    // i18n-keys
    'node-modules': 'Node.js packages',
    'rust-target': 'Rust build folders',
    'maven-target': 'Maven build folders',
    'python-venv': 'Python environments',
    'browser-caches': 'Browser caches',
    steam: 'Steam libraries',
    downloads: 'The Downloads folder',
    'app-caches': 'App caches (AppData)',
    containers: 'Docker data',
    'wsl-disks': 'WSL disks',
    'vm-images': 'Virtual machine disks',
  }
  const HINTS: Record<string, string> = {
    // i18n-keys
    'node-modules': 'node_modules',
    'rust-target': 'target, next to Cargo.toml',
    'maven-target': 'target, next to pom.xml',
    'python-venv': '.venv and venv',
    'browser-caches': 'Chrome, Edge, Brave, Firefox',
    'app-caches': 'Apps from the Microsoft Store may keep settings and files here',
    containers: 'Images, containers and the data in their volumes',
    'wsl-disks': 'ext4.vhdx: everything inside your Linux systems',
    'vm-images': '.vhdx, .vhd, .vdi, .vmdk and .qcow2, wherever they are',
  }
  const GROUPS = [
    {
      title: 'Things you can get again',
      about: 'Usually worth leaving out: programs download or build them again.',
      ids: ['node-modules', 'rust-target', 'maven-target', 'python-venv', 'browser-caches', 'steam'],
    },
    {
      title: 'Large folders',
      about: 'They may hold things you cannot get again. Look before leaving them out.',
      ids: ['downloads', 'app-caches', 'containers', 'wsl-disks', 'vm-images'],
    },
  ]

  let browsing = $state(false)
  let sizes = $state<Record<string, number> | null>(null)
  let top = $state<FolderInfo[]>([])
  /** The suggestions this build of the engine knows, in its order. */
  let known = $state<string[]>(Object.keys(LABELS))
  let patternText = $state('')
  // Follows the saved patterns; edits are saved when the field loses focus.
  $effect.pre(() => {
    patternText = what.patterns.join('\n')
  })

  // Stays on when the last chosen folder is taken off: ask for another, not
  // quietly go back to the whole user folder.
  let choosingOnly = $state(untrack(() => what.only.length > 0))
  const only = $derived(what.only.length > 0 || choosingOnly)
  $effect(() => {
    incomplete = only && what.only.length === 0
  })
  // Only matters when the whole user folder is saved.
  const cloud = $derived(only ? [] : top.filter((f) => f.cloud && !what.leave_out.includes(f.name)))

  onMount(() => {
    let stop: (() => void) | undefined
    void on.sizes((s) => (sizes = s)).then((u) => (stop = u))
    void api.countSizes()
    void api.folders('').then((list) => (top = list), () => {})
    void api.presets().then((list) => (known = list.filter((id) => id in LABELS)), () => {})
    return () => stop?.()
  })

  // Chosen folders that a backup would not save: gone (the list of folders
  // does not show those, so this is where they are taken off), or left out
  // by another choice.
  let unsaved = $state<Unsaved>({ missing: [], left_out: [] })
  $effect(() => {
    const now = $state.snapshot(what)
    let stale = false
    if (now.only.length === 0) unsaved = { missing: [], left_out: [] }
    else api.unsavedChosen(now).then((u) => !stale && (unsaved = u), () => {})
    return () => (stale = true)
  })
  const missing = $derived(unsaved.missing.filter((p) => what.only.includes(p)))
  const ruledOut = $derived(unsaved.left_out.filter((p) => what.only.includes(p)))
  const saved = $derived(what.only.filter((p) => !missing.includes(p) && !ruledOut.includes(p)))

  const update = (patch: Partial<What>) => change({ ...what, ...patch })
  /** Paths as Windows shows them. */
  const windowsPaths = (paths: string[]) => paths.map((p) => p.replaceAll('/', '\\')).join(', ')

  function toggleIn(list: string[], path: string, on: boolean): string[] {
    const rest = list.filter((p) => !inside(p, path))
    return on ? [...rest, path].sort() : rest
  }

  let before: string[] = []
  function setMode(toOnly: boolean) {
    choosingOnly = toOnly
    browsing = toOnly
    if (!toOnly) {
      if (what.only.length > 0) before = [...what.only]
      update({ only: [] })
    } else if (what.only.length === 0 && before.length > 0) {
      // Changing one's mind brings the chosen folders back.
      update({ only: before })
    }
  }

  function savePatterns() {
    const patterns = patternText
      .split('\n')
      .map((p) => p.trim())
      .filter(Boolean)
    if (patterns.join('\n') !== what.patterns.join('\n')) update({ patterns })
  }

  const presetSize = (id: string) => (sizes ? formatBytes(sizes[id] ?? 0) : t('counting…'))

  const isOff = (id: string) => what.presets.includes(id)
  // Every WSL disk is also a virtual machine disk (.vhdx): leaving those out
  // leaves it out too, whatever its own tick. Docker keeps most of its data
  // in such disks, but not all.
  const underDisks = (id: string) => id === 'wsl-disks' && isOff('vm-images')
  const isOut = (id: string) => isOff(id) || underDisks(id)

  // Suggestions in a fixed place (`PRESETS` in the engine) are also left out
  // when the folders leave their place out, whatever their tick. The others
  // can be anywhere.
  const PLACES: Record<string, string[]> = {
    'browser-caches': [
      'AppData/Local/Google/Chrome',
      'AppData/Local/Microsoft/Edge',
      'AppData/Local/BraveSoftware/Brave-Browser',
      'AppData/Local/Mozilla/Firefox',
    ],
    downloads: ['Downloads'],
    'app-caches': ['AppData/Local/Packages', 'AppData/Local/Microsoft/Windows/INetCache'],
    containers: ['AppData/Local/Docker'],
    'wsl-disks': ['AppData/Local/Packages', 'AppData/Local/wsl'],
  }
  const inside = (path: string, folder: string) => `${path}/`.toLowerCase().startsWith(`${folder}/`.toLowerCase())
  // With only some folders chosen, the folders left out before still count
  // inside a chosen one (`exclusions` in crates/app).
  const leftOut = $derived(
    what.only.length > 0
      ? what.leave_out.filter((out) => what.only.some((f) => inside(out, f)) && !what.only.some((f) => inside(f, out)))
      : what.leave_out,
  )
  // Ticking a folder saves all of it. Its own entry stays, for when the
  // whole user folder is chosen again.
  const chooseOnly = (path: string, on: boolean) =>
    update({
      only: toggleIn(what.only, path, on),
      leave_out: on ? what.leave_out.filter((out) => inside(path, out) || !inside(out, path)) : what.leave_out,
    })
  const notChosen = (id: string) =>
    what.only.length > 0 &&
    id in PLACES &&
    !PLACES[id].some((place) => what.only.some((folder) => inside(place, folder) || inside(folder, place)))
  const outByFolders = (id: string) =>
    notChosen(id) || (id in PLACES && PLACES[id].every((place) => leftOut.some((folder) => inside(place, folder))))
  const isKept = (id: string) => !isOut(id) && !outByFolders(id)
  const dockerDisksOut = $derived(isOff('vm-images') && !isOff('containers'))
  const covered = (f: FolderInfo) => {
    const id = f.presets.find(isOut)
    return id && id in LABELS ? t(LABELS[id]) : null
  }

  // At first only the largest suggestions, in an order that ticking does
  // not change; the others are one click away.
  const FEW = 4
  let showAll = $state(false)
  // WSL's and Docker's disks are counted under their own names, but this
  // choice leaves them out too.
  const weight = (id: string) =>
    sizes ? (sizes[id] ?? 0) + (id === 'vm-images' ? (sizes['wsl-disks'] ?? 0) + (sizes.containers ?? 0) : 0) : 0
  const largest = $derived(
    known
      .filter((id) => weight(id) > 0 && !outByFolders(id))
      .sort((a, b) => weight(b) - weight(a))
      .slice(0, FEW),
  )
  // Docker's disks are counted under Docker: no total when only they are out.
  // Sizes are of the whole user folder: no total when only part is saved.
  const outSize = $derived(
    sizes && what.only.length === 0 && !(dockerDisksOut && sizes.containers)
      ? known.filter(isOut).reduce((sum, id) => sum + (sizes![id] ?? 0), 0)
      : 0,
  )
  const names = (list: string[]) =>
    list.length > 3 ? t('{names} and {n} more', { names: windowsPaths(list.slice(0, 3)), n: list.length - 3 }) : windowsPaths(list)
  const advancedValue = $derived(
    what.patterns.length === 1 ? t('1 pattern') : what.patterns.length > 1 ? t('{n} patterns', { n: what.patterns.length }) : '',
  )

  // Until 1.0.0 a tick on a suggestion meant the opposite: say so once.
  const SEEN = 'ticks-mean-saved'
  let changed = $state(untrack(() => !fresh && what.presets.length > 0 && !localStorage.getItem(SEEN)))
  onMount(() => {
    if (!changed) localStorage.setItem(SEEN, '1')
  })
  function gotIt() {
    localStorage.setItem(SEEN, '1')
    changed = false
  }
</script>

{#snippet folders()}
  {#if browsing}
    {#if only}
      <Tree mode="only" chosen={what.only} {leftOut} {covered} toggle={chooseOnly} close={() => (browsing = false)} />
    {:else}
      <Tree
        mode="leave-out"
        chosen={what.leave_out}
        {covered}
        toggle={(p, on) => update({ leave_out: toggleIn(what.leave_out, p, on) })}
        close={() => (browsing = false)}
      />
    {/if}
  {:else}
    <div class="group">
      {#if only}
        <Row
          icon="folder"
          label={t('Choose folders')}
          value={what.only.length === 0
            ? t('Choose at least one folder. Until you do, the whole user folder is saved.')
            : names(saved) || t('None of the folders you chose.')}
          warn={saved.length === 0}
          open={() => (browsing = true)}
        />
      {:else}
        <Row
          icon="folder"
          label={t('Leave out folders')}
          value={leftOut.length > 0 ? names(leftOut) : t('None')}
          open={() => (browsing = true)}
        />
      {/if}
    </div>
    {#if only && what.only.length > 0 && leftOut.length > 0}
      <p class="small muted note">{t('Left out inside them: {names}', { names: names(leftOut) })}</p>
    {/if}
  {/if}
{/snippet}

{#snippet suggestion(id: string)}
  <label class="line">
    <input
      type="checkbox"
      checked={isKept(id)}
      disabled={underDisks(id) || (outByFolders(id) && !isOff(id))}
      onchange={(e) => update({ presets: toggleIn(what.presets, id, !e.currentTarget.checked) })}
    />
    <span class="grow">
      {t(LABELS[id])}
      {#if underDisks(id)}
        <span class="hint small muted">{t('left out with “{name}”', { name: t(LABELS['vm-images']) })}</span>
      {:else if outByFolders(id) && !isOff(id)}
        <span class="hint small muted">{notChosen(id) ? t('not in the folders you chose') : t('left out with its folder')}</span>
      {:else if id === 'containers' && dockerDisksOut}
        <span class="hint small muted">{t('Its virtual disks, with most of the data, are left out under “{name}”', { name: t(LABELS['vm-images']) })}</span>
      {:else if isOut(id) && GROUPS[1].ids.includes(id)}
        <span class="hint small muted">{t('Left out: it may hold things you cannot get again.')}</span>
      {:else if showAll && HINTS[id]}
        <span class="hint small muted">{t(HINTS[id])}</span>
      {/if}
    </span>
    <span class="small muted size">{sizes && !sizes[id] && weight(id) > 0 ? '' : presetSize(id)}</span>
  </label>
{/snippet}

<div class="stack loose">
  <div class="modes" role="radiogroup" aria-label={t('What to save')}>
    <label><input type="radio" name="what-mode" checked={!only} onchange={() => setMode(false)} />{t('Whole user folder')}</label>
    <label><input type="radio" name="what-mode" checked={only} onchange={() => setMode(true)} />{t('Only some folders')}</label>
  </div>

  {#if changed}
    <div class="banner info" role="status">
      <span>{t('This screen changed: a tick now always means “goes into the backup”. Your choices are the same.')}</span>
      <button class="btn" onclick={gotIt}>{t('Got it')}</button>
    </div>
  {/if}

  {#each missing as path (path)}
    <div class="banner warn" role="status">
      <span>{t('{name} is not in your user folder any more, so it is not saved. If you renamed or moved it, choose it again.', { name: windowsPaths([path]) })}</span>
      <button class="btn" onclick={() => update({ only: toggleIn(what.only, path, false) })}>{t('Take it off')}</button>
    </div>
  {/each}

  {#each ruledOut as path (path)}
    <div class="banner warn" role="status">
      <span>{t('{name} is not saved: a suggestion or a pattern below leaves it out, or it is marked as a cache.', { name: windowsPaths([path]) })}</span>
      <button class="btn" onclick={() => update({ only: toggleIn(what.only, path, false) })}>{t('Take it off')}</button>
    </div>
  {/each}

  {#if only}<div class="stack tight">{@render folders()}</div>{/if}

  <section class="stack tight">
    <div class="row between">
      <h2 class="group-title">{t('Ticked goes into the backup')}</h2>
      {#if outSize > 0}<span class="small muted note">{t('{size} left out', { size: formatBytes(outSize) })}</span>{/if}
    </div>
    {#if showAll}
      {#each GROUPS as group (group.title)}
        <p class="small muted note about"><strong>{t(group.title)}.</strong> {t(group.about)}</p>
        <div class="group">
          {#each group.ids.filter((id) => known.includes(id)) as id (id)}{@render suggestion(id)}{/each}
        </div>
      {/each}
    {:else}
      <div class="group">
        {#each largest as id (id)}{@render suggestion(id)}{/each}
        {#if !sizes}<div class="line small muted" role="status">{t('Looking for large folders…')}</div>{/if}
        <Row label={t('Show all {n}', { n: known.length })} open={() => (showAll = true)} />
      </div>
    {/if}
    {#if showAll}
      <div><button class="link small note" onclick={() => (showAll = false)}>{t('Show fewer')}</button></div>
    {/if}
    {#if what.only.length > 0}
      <p class="small muted note">{t('Sizes are for your whole user folder.')}</p>
    {/if}
  </section>

  {#each cloud as f (f.name)}
    <div class="banner info">
      <span>{t('{name} is already kept in the cloud. You may not need it in this backup too.', { name: f.name })}</span>
      <button class="btn" onclick={() => update({ leave_out: toggleIn(what.leave_out, f.name, true) })}>{t('Leave it out')}</button>
    </div>
  {/each}

  {#if !only}<div class="stack tight">{@render folders()}</div>{/if}

  <details class="group">
    <summary class="line">
      <span class="grow">
        {t('Advanced')}
        {#if advancedValue}<span class="hint small muted">{advancedValue}</span>{/if}
      </span>
      <span class="arrow"><Icon name="next" size={18} /></span>
    </summary>
    <div class="inside stack">
      <div>
        <label for="patterns">{t('Leave out by pattern')}</label>
        <p class="small muted">{t('One pattern per line, from your user folder: Videos\\*.iso. Start it with **\\ to look in every folder: **\\*.iso')}</p>
        <textarea id="patterns" rows="3" bind:value={patternText} onblur={savePatterns} spellcheck="false"></textarea>
      </div>
      <p class="small muted">{t('Always left out: temporary files (AppData\\Local\\Temp) and the Windows registry files. Online-only OneDrive files are counted but never downloaded.')}</p>
    </div>
  </details>
</div>

<style>
  .loose {
    gap: 20px;
  }

  .modes {
    display: flex;
    gap: 4px;
    padding: 4px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }

  .modes label {
    position: relative;
    flex: 1;
    margin: 0;
    padding: 9px 12px;
    font-size: 0.9375rem;
    text-align: center;
    color: var(--muted);
    border-radius: 10px;
    cursor: pointer;
  }

  .modes input {
    position: absolute;
    opacity: 0;
  }

  .modes label:has(input:checked) {
    color: var(--accent);
    background: var(--accent-soft);
  }

  .modes label:has(input:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }

  .grow {
    flex: 1;
    min-width: 0;
  }

  .note {
    margin: 0 4px;
  }

  .about:not(:first-of-type) {
    margin-top: 10px;
  }

  .hint {
    display: block;
  }

  .size {
    white-space: nowrap;
  }

  summary {
    list-style: none;
    cursor: pointer;
  }

  .arrow {
    display: flex;
    transition: transform 0.12s;
  }

  details[open] .arrow {
    transform: rotate(90deg);
  }

  .inside {
    padding: 6px 16px 16px;
  }

  textarea {
    width: 100%;
    margin-top: 6px;
    padding: 8px 10px;
    font: inherit;
    font-family: ui-monospace, monospace;
    color: var(--text);
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
  }
</style>
