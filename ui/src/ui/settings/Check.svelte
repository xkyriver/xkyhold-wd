<script lang="ts">
  import { formatWhen, t } from '../../lib/i18n.svelte'
  import { app, checkBackup, stopJob } from '../../state/app.svelte'

  const status = $derived(app.status!)
  const last = $derived(app.lastCheck)
  const checking = $derived(app.job?.kind === 'check')
</script>

{#if checking}
  <div class="banner info" role="status">
    <span>
      {t('Checking…')}
      {#if app.job!.files > 0}{t('{n} pieces of data checked', { n: app.job!.files.toLocaleString() })}{/if}
    </span>
    <button class="btn" onclick={stopJob}>{t('Stop')}</button>
  </div>
{:else if last}
  <div class="banner {last.ok ? 'ok' : 'warn'}" role="status">
    <span>{formatWhen(last.time)}: {last.text}</span>
  </div>
{/if}
<p class="small muted">{t('Makes sure every part of your backup is there. The full check also reads all of the backup, which takes longer.')}</p>
<div class="row">
  <button class="btn" onclick={() => checkBackup(false)} disabled={!status.open || !!app.job}>{t('Check')}</button>
  <button class="btn" onclick={() => checkBackup(true)} disabled={!status.open || !!app.job}>{t('Full check')}</button>
</div>
