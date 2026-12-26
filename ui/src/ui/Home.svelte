<script lang="ts">
  import { formatBytes } from '../lib/format'
  import { fileCount, formatWhen, t } from '../lib/i18n.svelte'
  import { reminder } from '../lib/reminder'
  import { api } from '../lib/api'
  import { app, backupAccount, backupNow, checkSummary, openBackup, stopJob } from '../state/app.svelte'
  import type { Page } from '../state/app.svelte'
  import Fold from './Fold.svelte'
  import Loading from './Loading.svelte'
  import Row from './Row.svelte'
  import StatusCard from './StatusCard.svelte'
  import Unlock from './Unlock.svelte'

  const status = $derived(app.status!)
  const EVERY: Record<string, string> = {
    // i18n-keys
    off: 'Off',
    hourly: 'Every hour',
    daily: 'Every day',
    weekly: 'Every week',
  }
  const last = $derived(status.settings.last_backup)
  const working = $derived(app.job?.kind === 'backup')
  // Answered by choosing again: what is no longer chosen is not missing.
  const missing = $derived((last?.missing ?? []).filter((p) => status.settings.what.only.includes(p)))
  const overdue = $derived(!!last && reminder(last.time, status.settings.remind_days).due)
  const target = $derived(status.settings.backup)

  const title = $derived.by(() => {
    if (!last && app.opening) return t('Opening your backup…')
    if (!last) return t('No backup yet')
    if (overdue) return t('Time for a backup')
    if (missing.length > 0) return t('Your backup needs your attention')
    return t('Your files are safe')
  })

  const windowsPath = (path: string) => path.replaceAll('/', '\\')

  function settings(page: Page | null) {
    app.view = 'settings'
    app.page = page
  }
</script>

{#if app.needsPassword && !status.open}
  <Unlock />
{:else if working && app.job}
  {#if app.job.cleaning}
    <StatusCard mark="busy" title={t('Removing old backups…')} line={t('Your new backup is already safe.')} />
  {:else if app.job.repairing}
    <StatusCard mark="busy" title={t('Repairing your backup…')}>
      <p class="small muted">{t('The last check found missing data. What this computer still has is sent again.')}</p>
      <div><button class="btn" onclick={stopJob}>{t('Stop')}</button></div>
    </StatusCard>
  {:else}
    <StatusCard
      mark="busy"
      title={t('Backing up…')}
      line={app.job.files === 0 && !app.job.current ? t('Getting ready…') : `${fileCount(app.job.files)} · ${formatBytes(app.job.bytes)}`}
    >
      <p class="small muted current">{app.job.current || ' '}</p>
      <div><button class="btn" onclick={stopJob}>{t('Stop')}</button></div>
      <p class="small muted">{t('Keep this window open until the backup finishes. If it stops, the next backup continues where it left off.')}</p>
    </StatusCard>
  {/if}
{:else}
  <StatusCard
    mark={overdue || missing.length > 0 ? 'due' : last ? 'ok' : 'none'}
    {title}
    line={last ? t('Last backup: {when}', { when: formatWhen(last.time) }) : app.opening ? '' : t('Make your first backup now.')}
  >
    {#if status.open && !status.writable}
      <p class="small muted">
        {t('This backup was made by XkyHold in a browser. You can restore from it, but new backups need a backup made by XkyHold-wd.')}
      </p>
    {:else if status.open}
      {#if status.running_here}
        <p class="small muted">{t('Another backup is running on this computer right now. Wait for it to finish.')}</p>
      {/if}
      <div>
        <button class="btn primary big" onclick={backupNow} disabled={!!app.job || app.opening || status.running_here}>
          {t('Back up now')}
        </button>
      </div>
    {:else if app.opening}
      <!-- What is known shows at once; only the button waits. -->
      <div class="row">
        <button class="btn primary big" disabled>{t('Back up now')}</button>
        <Loading label={t('Opening your backup…')} />
      </div>
    {:else}
      <div><button class="btn primary" onclick={openBackup}>{t('Try again')}</button></div>
    {/if}
  </StatusCard>

  {#if missing.length > 0}
    <div class="group">
      <Fold icon="folder" warn label={t('Folders you chose to save are missing')} value={missing.map(windowsPath).join(', ')}>
        <p class="small">{t('They were not there at the last backup, so they are not in it:')}</p>
        <ul class="paths small">
          {#each missing as path (path)}<li>{windowsPath(path)}</li>{/each}
        </ul>
        <p class="small muted">
          {t('If you renamed or moved them, choose them again. If you deleted them, take them off the list. Earlier backups that have them are kept until then.')}
        </p>
        <div><button class="btn" onclick={() => settings('what')}>{t('Choose what to save')}</button></div>
      </Fold>
    </div>
  {/if}

  <div class="group">
    <Row
      icon={target?.kind === 'drive' ? 'cloud' : 'disk'}
      label={target?.kind === 'drive' ? t('Google Drive · {name}', { name: target.name }) : (target?.path ?? '')}
      value={[target?.kind === 'drive' && backupAccount(), last && `${fileCount(last.files)} · ${formatBytes(last.bytes)}`].filter(Boolean).join(' · ')}
      open={() => settings('place')}
    />
    {#if status.scheduler}
      <Row icon="clock" label={t('Automatic backup')} value={t(EVERY[status.settings.automatic])} open={() => settings(null)} />
    {/if}
    <Row icon="shield" label={t('Check backup')} value={checkSummary()} warn={!!app.lastCheck && !app.lastCheck.ok} open={() => settings('check')} />
    {#if last?.skipped}
      <Fold
        icon="file"
        label={last.skipped === 1
          ? t('1 file could not be read in the last backup.')
          : t('{n} files could not be read in the last backup.', { n: last.skipped })}
      >
        <p class="small muted">
          {t('Your user has no permission to open them, or they changed at that moment. The rest of the backup is complete. If you do not need them, leave their folder out in Settings.')}
        </p>
      </Fold>
    {/if}
    {#if last?.not_stored}
      <!-- Decision D2: in use, online-only or bad names; the list stays on this computer. -->
      <Fold
        icon="file"
        label={last.not_stored === 1 ? t('1 item was not saved in the last backup') : t('{n} items were not saved in the last backup', { n: last.not_stored })}
        value={t('In use, online-only or with an invalid name')}
      >
        <p class="small muted">
          {t('Close the programs that use them and make another backup. Online-only files stay in your OneDrive: they are not downloaded.')}
        </p>
        {#if status.issues_file}
          <div><button class="btn" onclick={() => api.openIssues()}>{t('Show the list')}</button></div>
        {/if}
      </Fold>
    {/if}
  </div>
{/if}

<style>
  .paths {
    max-height: 220px;
    margin: 0;
    padding-left: 18px;
    overflow: auto;
    overflow-wrap: anywhere;
  }

  .current {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
