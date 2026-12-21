<script lang="ts">
  import { env } from '$env/dynamic/public'
  import { t } from '$lib/l10n'
  import NoBibleWarning from '$kit/NoBibleWarning.svelte'
  import { languagesLackingBibleStore, loadNoBibleLanguages } from '$lib/stet/stores/NoBibleStore'

  // STET: a language with no Bible text is not a block. The document is still made, with empty verse cells for that language and a warning in the file (`no_usfm_resource`), so the
  // note is the quiet one (not blocking) and Generate stays enabled (settings page).
</script>

<NoBibleWarning
  blocking={false}
  languages={$languagesLackingBibleStore}
  message={() => $t('stet_no_bible')}
  load={() => loadNoBibleLanguages(env.PUBLIC_BACKEND_API_URL)}
/>
