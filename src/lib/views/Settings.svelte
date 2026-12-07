<script lang="ts">
  import { DatabaseBackup, Server, TriangleAlert } from "@lucide/svelte";
  import { ask } from "@tauri-apps/plugin-dialog";
  import { onMount } from "svelte";

  import { locale, translatorFor, type MessageKey } from "../i18n";
  import {
    ACCENTS,
    LOCALES,
    preferences,
    setPreferences,
    THEME_CHOICES,
    type Accent,
    type CalendarStyle,
    type DigitStyle,
    type Locale,
    type ThemeChoice,
  } from "../settings";
  import Card from "../components/Card.svelte";
  import Button from "../components/Button.svelte";
  import Mark from "../components/Mark.svelte";
  import RatingCriteriaEditor from "../components/RatingCriteriaEditor.svelte";
  import {
    backupLibrary,
    getAppInfo,
    getLibraryHealth,
    hermesStart,
    hermesStatus,
    hermesStop,
    hermesTokenRegenerate,
    listBackups,
    restoreBackup,
    setSetting,
    verifyBackup,
  } from "../api";
  import type { AppErrorDto, AppInfo, LibraryHealth } from "@/bindings";
  import type { BackupInfo, BackupVerification, HermesStatus } from "../api";
  import { messageFor } from "../errors";
  import { formatNumber } from "../format";
  import { toast } from "../toast";

  /**
   * Settings → Appearance & language.
   *
   * Every control here is a **live preview**: changing it updates `<html data-theme>` and
   * `<html dir>` immediately, with no save button and no reload. That is the whole point of
   * having one token layer — a preference change is a CSS variable change, not a re-render.

   * Storage, Hermes and About are live reads of the real backend (`app_info`,
   * `library_health`, `backup_library`), loaded with the page; outside the shell they
   * keep their designed empty values instead of pretending.
   */

  let t = $derived(translatorFor($locale));

  const THEME_LABELS: Record<ThemeChoice, MessageKey> = {
    light: "shell.theme.light",
    dark: "shell.theme.dark",
    sepia: "shell.theme.sepia",
    system: "shell.theme.system",
  } as const;

  const ACCENT_LABELS: Record<Accent, MessageKey> = {
    green: "accent.green",
    indigo: "accent.indigo",
    plum: "accent.plum",
    terracotta: "accent.terracotta",
    ocean: "accent.ocean",
    blue: "accent.blue",
    gold: "accent.gold",
  } as const;

  const CALENDARS: CalendarStyle[] = ["gregorian", "hijri", "both"];
  const DIGITS: DigitStyle[] = ["arabic-indic", "western"];

  /**
   * Digit and calendar options carry hyphenated TS union members (`arabic-indic`), but i18n keys
   * are dotted and shaped like Rust identifiers — the naming test enforces it, because keys are
   * derived from Rust error codes. Mapping them explicitly is what keeps the hyphen out of the key
   * *and* makes the compiler prove every option has a real translation.
   */
  const DIGIT_LABELS: Record<DigitStyle, MessageKey> = {
    western: "settings.digits.western",
    "arabic-indic": "settings.digits.arabic_indic",
  };

  const CALENDAR_LABELS: Record<CalendarStyle, MessageKey> = {
    gregorian: "settings.calendar.gregorian",
    hijri: "settings.calendar.hijri",
    both: "settings.calendar.both",
  };

  // ── Storage, Hermes and About — live reads, not placeholders ───────────────────────────

  let info = $state<AppInfo | null>(null);
  let infoError = $state<AppErrorDto | null>(null);
  let health = $state<LibraryHealth | null>(null);
  let creatingBackup = $state(false);
  let hermes = $state<HermesStatus | null>(null);
  let hermesBusy = $state(false);
  let hermesTokenBusy = $state(false);
  let backups = $state<BackupInfo[]>([]);
  let backupBusy = $state(false);
  let verifyingBackup = $state<string | null>(null);
  let restoringBackup = $state<string | null>(null);
  let backupReports = $state<Record<string, BackupVerification>>({});

  /** Human size for the health card; MB granularity is right for a local database. */
  const sizeOf = (bytes: number): string => {
    const mb = bytes / (1024 * 1024);
    return mb >= 1 ? `${formatNumber(mb, { digits: $preferences.digits })} MB` : `${formatNumber(bytes, { digits: $preferences.digits })} B`;
  };
  const backupDate = (timestamp: number): string =>
    new Intl.DateTimeFormat($locale === "ar" ? "ar" : "en", {
      dateStyle: "medium",
      timeStyle: "short",
      numberingSystem: $preferences.digits === "western" ? "latn" : "arab",
    }).format(timestamp);

  async function reloadInfo(): Promise<void> {
    const res = await getAppInfo();
    if (res.status === "ok") {
      info = res.data;
      infoError = null;
    } else {
      infoError = res.error;
    }
  }

  async function reloadHealth(): Promise<void> {
    const res = await getLibraryHealth();
    health = res.status === "ok" ? res.data : null;
  }

  async function reloadHermes(): Promise<void> {
    const res = await hermesStatus();
    if (res.status === "ok") hermes = res.data;
    else toast.error(messageFor(res.error, t));
  }

  async function runBackup(): Promise<void> {
    creatingBackup = true;
    const res = await backupLibrary();
    if (res.status === "ok") {
      toast.success(t("toast.backupDone"));
      await reloadBackups();
    } else toast.error(messageFor(res.error, t));
    creatingBackup = false;
  }

  async function reloadBackups(): Promise<void> {
    backupBusy = true;
    const res = await listBackups();
    if (res.status === "ok") {
      backups = res.data;
      backupReports = {};
    } else {
      toast.error(messageFor(res.error, t));
    }
    backupBusy = false;
  }

  async function verifySavedBackup(backup: BackupInfo): Promise<void> {
    verifyingBackup = backup.path;
    const res = await verifyBackup(backup.path);
    if (res.status === "ok") {
      backupReports[backup.path] = res.data;
    } else {
      toast.error(messageFor(res.error, t));
    }
    verifyingBackup = null;
  }

  async function restoreSavedBackup(backup: BackupInfo): Promise<void> {
    let confirmed = false;
    try {
      confirmed = await ask(
        t("settings.backups.restoreConfirm", {
          backup: backup.name,
          database: info?.db_path ?? "library.db",
        }),
        { kind: "warning" },
      );
    } catch (error) {
      console.error("Backup restore confirmation dialog failed", error);
      toast.error(t("transfer.dialog.failed"));
      return;
    }
    if (!confirmed) return;

    restoringBackup = backup.path;
    const res = await restoreBackup(backup.path);
    if (res.status === "ok") {
      toast.success(t("settings.backups.restored", { path: res.data.safety_snapshot }));
      await Promise.all([reloadBackups(), reloadHealth(), reloadInfo()]);
    } else {
      toast.error(messageFor(res.error, t));
    }
    restoringBackup = null;
  }

  async function toggleHermes(): Promise<void> {
    if (hermesBusy || hermes === null) return;
    hermesBusy = true;
    try {
      const target = hermes.running ? hermesStop() : hermesStart();
      const res = await target;
      if (res.status === "ok") {
        hermes = res.data;
        await setSetting("hermes.server.enabled", hermes.running);
        toast.success(t(hermes.running ? "toast.hermesStarted" : "toast.hermesStopped"));
      } else {
        toast.error(messageFor(res.error, t));
      }
    } finally {
      hermesBusy = false;
    }
  }

  async function copyHermesToken(): Promise<void> {
    const token = hermes?.token;
    if (token == null) return;
    try {
      await navigator.clipboard.writeText(token);
      toast.success(t("toast.hermesTokenCopied"));
    } catch (error) {
      console.error("Hermes token copy failed", error);
      toast.error(t("toast.hermesTokenCopyFailed"));
    }
  }

  async function regenerateHermesToken(): Promise<void> {
    if (hermesTokenBusy) return;
    let confirmed = false;
    try {
      confirmed = await ask(t("settings.hermes.token.regenerateConfirm"), { kind: "warning" });
    } catch (error) {
      console.error("Hermes token confirmation dialog failed", error);
      toast.error(t("transfer.dialog.failed"));
      return;
    }
    if (!confirmed) return;

    hermesTokenBusy = true;
    try {
      const res = await hermesTokenRegenerate();
      if (res.status === "ok") {
        hermes = res.data;
        toast.success(t("toast.hermesTokenRegenerated"));
      } else {
        toast.error(messageFor(res.error, t));
      }
    } finally {
      hermesTokenBusy = false;
    }
  }

  onMount(() => {
    void reloadInfo();
    void reloadHealth();
    void reloadHermes();
    void reloadBackups();
  });

  let heading = "section";
</script>

<div class="mx-auto flex max-w-3xl flex-col gap-[var(--sp-6)] px-[var(--sp-6)] py-[var(--sp-6)]">
  <h1 class="text-[var(--fs-2xl)] font-semibold">{t("settings.title")}</h1>

  <!-- Language & direction -->
  <Card>
    <h2 class="mb-[var(--sp-4)] text-[var(--fs-md)] font-semibold">{t("settings.language")}</h2>
    <div class="flex flex-wrap gap-[var(--sp-2)]" role="radiogroup" aria-label={t("shell.language")}>
      {#each LOCALES as code (code)}
        <button
          type="button"
          role="radio"
          aria-checked={$preferences.locale === code}
          onclick={() => setPreferences({ locale: code as Locale })}
          class="rounded-[var(--r-md)] border px-[var(--sp-4)] py-[var(--sp-2)] text-[var(--fs-base)] transition-colors {$preferences.locale === code
            ? 'border-accent bg-accent-soft text-accent-soft-ink font-medium'
            : 'border-border-2 bg-surface-1 text-ink-2 hover:bg-surface-2'}"
        >
          {code === "ar" ? "العربية · RTL" : "English · LTR"}
        </button>
      {/each}
    </div>
  </Card>

  <!-- Theme -->
  <Card>
    <h2 class="mb-[var(--sp-4)] text-[var(--fs-md)] font-semibold">{t("settings.appearance")}</h2>
    <div class="grid grid-cols-2 gap-[var(--sp-3)] sm:grid-cols-4" role="radiogroup" aria-label={t("shell.theme")}>
      {#each THEME_CHOICES as choice (choice)}
        {@const resolved = choice === "system" ? "light" : choice}
        <button
          type="button"
          role="radio"
          aria-checked={$preferences.theme === choice}
          onclick={() => setPreferences({ theme: choice })}
          class="group flex flex-col items-center gap-[var(--sp-2)] rounded-[var(--r-md)] border p-[var(--sp-2)] transition-colors {$preferences.theme === choice
            ? 'border-accent'
            : 'border-border-2 hover:border-border-2'}"
        >
          <!-- Swatch uses the real tokens, so the preview cannot drift from the theme. -->
          <span
            class="h-12 w-full rounded-[var(--r-sm)] border border-border-1"
            style="background: var(--surface-0)"
          >
            <span
              class="mt-[var(--sp-3)] ms-[var(--sp-3)] block h-2 w-8 rounded-full"
              style="background: var(--accent)"
            ></span>
          </span>
          <span class="text-[var(--fs-sm)] text-ink-2">{t(THEME_LABELS[choice])}</span>
          {#if resolved === "dark"}
            <span class="sr-only">{resolved}</span>
          {/if}
        </button>
      {/each}
    </div>

    <h3 class="mt-[var(--sp-5)] mb-[var(--sp-3)] text-[var(--fs-base)] font-medium">
      {t("settings.accent")}
    </h3>
    <div class="flex flex-wrap gap-[var(--sp-2)]" role="radiogroup" aria-label={t("settings.accent")}>
      {#each ACCENTS as accent (accent)}
        <button
          type="button"
          role="radio"
          aria-checked={$preferences.accent === accent}
          onclick={() => setPreferences({ accent })}
          title={t(ACCENT_LABELS[accent])}
          aria-label={t(ACCENT_LABELS[accent])}
          class="grid size-9 place-items-center rounded-[var(--r-full)] border-2 transition-transform {$preferences.accent === accent
            ? 'border-ink-1 scale-110'
            : 'border-transparent hover:scale-105'}"
          style="background: var(--swatch)"
          data-accent={accent}
        >
          <span class="sr-only">{t(ACCENT_LABELS[accent])}</span>
        </button>
      {/each}
    </div>
  </Card>

  <!-- Numerals & calendar -->
  <Card>
    <h2 class="mb-[var(--sp-4)] text-[var(--fs-md)] font-semibold">{t("settings.digits")}</h2>
    <div class="flex flex-wrap gap-[var(--sp-2)]" role="radiogroup" aria-label={t("settings.digits")}>
      {#each DIGITS as style (style)}
        <button
          type="button"
          role="radio"
          aria-checked={$preferences.digits === style}
          onclick={() => setPreferences({ digits: style })}
          class="rounded-[var(--r-md)] border px-[var(--sp-4)] py-[var(--sp-2)] font-medium transition-colors {$preferences.digits === style
            ? 'border-accent bg-accent-soft text-accent-soft-ink'
            : 'border-border-2 bg-surface-1 text-ink-2 hover:bg-surface-2'}"
        >
          <span class="bidi-ltr">{t(DIGIT_LABELS[style])}</span>
        </button>
      {/each}
    </div>

    <h2 class="mt-[var(--sp-5)] mb-[var(--sp-3)] text-[var(--fs-md)] font-semibold">
      {t("settings.calendar")}
    </h2>
    <div class="flex flex-wrap gap-[var(--sp-2)]" role="radiogroup" aria-label={t("settings.calendar")}>
      {#each CALENDARS as cal (cal)}
        <button
          type="button"
          role="radio"
          aria-checked={$preferences.calendar === cal}
          onclick={() => setPreferences({ calendar: cal })}
          class="rounded-[var(--r-md)] border px-[var(--sp-4)] py-[var(--sp-2)] text-[var(--fs-base)] transition-colors {$preferences.calendar === cal
            ? 'border-accent bg-accent-soft text-accent-soft-ink'
            : 'border-border-2 bg-surface-1 text-ink-2 hover:bg-surface-2'}"
        >
          {t(CALENDAR_LABELS[cal])}
        </button>
      {/each}
    </div>

    <!-- Live sample so the effect of the two controls above is immediately visible. -->
    <p
      class="mt-[var(--sp-5)] rounded-[var(--r-md)] border border-border-1 bg-surface-2 px-[var(--sp-4)] py-[var(--sp-3)] text-[var(--fs-base)] text-ink-2"
    >
      <span class="text-ink-3">{heading}</span>
      <span class="bidi-auto">
        {new Intl.DateTimeFormat($locale === "ar" ? "ar" : "en", {
          day: "numeric",
          month: "long",
          year: "numeric",
        }).format(new Date())}
      </span>
    </p>
  </Card>

  <RatingCriteriaEditor />

  <!-- Storage: backup now + live health numbers. -->
  <Card>
    <div class="flex flex-wrap items-center justify-between gap-[var(--sp-3)]">
      <h2 class="flex items-center gap-2 text-[var(--fs-md)] font-semibold">
        <DatabaseBackup class="size-5 shrink-0 text-ink-3 no-mirror" strokeWidth={1.75} />
        {t("settings.storage")}
      </h2>
      <Button
        variant="secondary"
        loading={creatingBackup}
        disabled={creatingBackup || restoringBackup !== null}
        onclick={() => void runBackup()}
      >
        {t("settings.backupNow")}
      </Button>
    </div>

    {#if infoError !== null}
      <p role="alert" class="mt-[var(--sp-3)] bidi-auto text-[var(--fs-sm)] text-danger" dir="auto">
        {messageFor(infoError, t)}
      </p>
    {:else if info === null}
      <p class="mt-[var(--sp-3)] text-[var(--fs-sm)] text-ink-3">{t("common.loading")}</p>
    {:else}
      <dl class="mt-[var(--sp-3)] grid grid-cols-2 gap-[var(--sp-3)] sm:grid-cols-3">
        <div class="flex flex-col gap-0.5">
          <dt class="text-[var(--fs-sm)] text-ink-3">{t("settings.health.dbSize")}</dt>
          <dd class="tnum bidi-ltr text-[var(--fs-base)] text-ink-1">{sizeOf(health?.db_bytes ?? 0)}</dd>
        </div>
        <div class="flex flex-col gap-0.5">
          <dt class="text-[var(--fs-sm)] text-ink-3">{t("settings.about.dataDir")}</dt>
          <dd class="tnum bidi-ltr text-[var(--fs-base)] text-ink-1">{sizeOf(info.data_dir_bytes)}</dd>
        </div>
        <div class="flex flex-col gap-0.5">
          <dt class="text-[var(--fs-sm)] text-ink-3">{t("settings.health.integrity")}</dt>
          <dd class="text-[var(--fs-base)] {health === null || health.integrity_ok ? 'text-ink-1' : 'text-danger'}">
            {health === null ? t("common.loading") : health.integrity_ok ? t("settings.health.ok") : t("settings.health.notOk")}
          </dd>
        </div>
      </dl>
      {#if health !== null && !health.integrity_ok}
        <p role="alert" class="mt-[var(--sp-2)] flex items-center gap-2 text-[var(--fs-sm)] text-danger">
          <TriangleAlert class="size-4 no-mirror" strokeWidth={2} />
          <span class="bidi-ltr" dir="ltr">{health.integrity}</span>
        </p>
      {/if}
      <p class="mt-[var(--sp-2)] text-[var(--fs-sm)] text-ink-3">{t("settings.backupDone")}</p>
      <div class="mt-[var(--sp-5)] border-t border-border-1 pt-[var(--sp-4)]">
        <div class="mb-[var(--sp-3)] flex items-center justify-between gap-[var(--sp-3)]">
          <h3 class="text-[var(--fs-base)] font-medium">{t("settings.backups.title")}</h3>
          <Button variant="ghost" loading={backupBusy} onclick={() => void reloadBackups()}>
            {t("settings.health.rerun")}
          </Button>
        </div>
        {#if backups.length === 0}
          <p class="text-[var(--fs-sm)] text-ink-3">
            {backupBusy ? t("common.loading") : t("settings.backups.empty")}
          </p>
        {:else}
          <ul class="flex flex-col gap-[var(--sp-3)]">
            {#each backups as backup (backup.path)}
              <li class="rounded-[var(--r-md)] border border-border-1 bg-surface-1 p-[var(--sp-3)]">
                <div class="flex flex-wrap items-start justify-between gap-[var(--sp-3)]">
                  <div class="min-w-0 flex-1">
                    <p class="break-all text-[var(--fs-sm)] font-medium text-ink-1" dir="auto">{backup.name}</p>
                    <p class="mt-1 text-[var(--fs-xs)] text-ink-3">
                      {t("settings.backups.size")}: {sizeOf(backup.size_bytes)}
                      ·
                      {t("settings.backups.modified")}: {backupDate(backup.modified_at_ms)}
                    </p>
                  </div>
                  <div class="flex flex-wrap gap-[var(--sp-2)]">
                    <Button
                      variant="secondary"
                      loading={verifyingBackup === backup.path}
                      disabled={verifyingBackup !== null || restoringBackup !== null}
                      onclick={() => void verifySavedBackup(backup)}
                    >
                      {t("settings.backups.verify")}
                    </Button>
                    <Button
                      variant="secondary"
                      loading={restoringBackup === backup.path}
                      disabled={restoringBackup !== null || verifyingBackup !== null}
                      onclick={() => void restoreSavedBackup(backup)}
                    >
                      {t("settings.backups.restore")}
                    </Button>
                  </div>
                </div>
                {#if backupReports[backup.path] !== undefined}
                  {@const report = backupReports[backup.path]}
                  <p
                    class="mt-[var(--sp-2)] text-[var(--fs-sm)] {report.valid ? 'text-success' : 'text-danger'}"
                    role="status"
                  >
                    {report.valid ? t("settings.backups.valid") : t("settings.backups.invalid")}
                    · {report.integrity}
                    · {t("settings.about.schema")}: {report.schema_version ?? "—"}
                  </p>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      </div>
    {/if}
  </Card>

  <!-- Hermes: the opt-in loopback API. The setting persists; the button reflects the live state. -->
  <Card>
    <div class="flex flex-wrap items-center justify-between gap-[var(--sp-3)]">
      <div class="min-w-[14rem] flex-1">
        <h2 class="flex items-center gap-2 text-[var(--fs-md)] font-semibold">
          <Server class="size-5 shrink-0 text-ink-3 no-mirror" strokeWidth={1.75} />
          {t("settings.hermes")}
        </h2>
        <p class="mt-1 text-[var(--fs-sm)] text-ink-3">{t("settings.hermes.body")}</p>
      </div>
      <div class="flex items-center gap-[var(--sp-3)]">
        <span class="rounded-[var(--r-full)] border border-border-2 px-2.5 py-0.5 text-[var(--fs-sm)] {hermes?.running === true ? 'bg-success-soft text-success' : 'text-ink-2'}">
          {t(hermes?.running === true ? "settings.hermes.state.running" : "settings.hermes.state.stopped")}
        </span>
        <Button
          variant={hermes?.running === true ? "secondary" : "primary"}
          loading={hermesBusy}
          disabled={hermes === null}
          onclick={() => void toggleHermes()}
        >
          {t(hermes?.running === true ? "settings.hermes.stop" : "settings.hermes.start")}
        </Button>
      </div>
    </div>
    {#if hermes?.running === true}
      <p class="mt-[var(--sp-2)] bidi-ltr tnum text-[var(--fs-sm)] text-ink-3" dir="ltr">http://{hermes.addr}</p>
    {/if}
    {#if hermes?.token != null}
      <div class="mt-[var(--sp-4)]">
        <p class="mb-[var(--sp-2)] text-[var(--fs-sm)] font-medium text-ink-2">{t("settings.hermes.token.label")}</p>
        <div class="flex flex-wrap items-center gap-[var(--sp-2)]">
          <code class="min-w-0 flex-1 break-all rounded-[var(--r-md)] bg-surface-2 px-[var(--sp-3)] py-[var(--sp-2)] text-[var(--fs-sm)] text-ink-1" dir="ltr">{hermes.token}</code>
          <Button
            variant="secondary"
            disabled={hermesTokenBusy}
            onclick={() => void copyHermesToken()}
          >
            {t("settings.hermes.token.copy")}
          </Button>
          <Button
            variant="secondary"
            loading={hermesTokenBusy}
            onclick={() => void regenerateHermesToken()}
          >
            {t("settings.hermes.token.regenerate")}
          </Button>
        </div>
      </div>
    {/if}
  </Card>

  <!-- About -->
  <Card>
    <div class="flex items-center gap-[var(--sp-4)]">
      <Mark class="size-12 shrink-0" title={t("app.name")} />
      <div>
        <h2 class="text-[var(--fs-lg)] font-semibold text-ink-1">{t("app.name")}</h2>
        <p class="text-[var(--fs-sm)] text-ink-3">{t("app.tagline")}</p>
      </div>
    </div>
    <p class="mt-[var(--sp-4)] text-[var(--fs-sm)] text-ink-2">{t("about.noTelemetry")}</p>
    {#if info !== null}
      <dl class="mt-[var(--sp-4)] grid grid-cols-1 gap-[var(--sp-2)] sm:grid-cols-2">
        <div class="flex flex-col gap-0.5">
          <dt class="text-[var(--fs-sm)] text-ink-3">{t("settings.about.version")}</dt>
          <dd class="tnum bidi-ltr text-[var(--fs-base)] text-ink-1">{info.version}</dd>
        </div>
        <div class="flex flex-col gap-0.5">
          <dt class="text-[var(--fs-sm)] text-ink-3">{t("settings.about.schema")}</dt>
          <dd class="tnum bidi-ltr text-[var(--fs-base)] text-ink-1">{info.schema_version} / {info.embedded_migrations}</dd>
        </div>
        <div class="flex flex-col gap-0.5">
          <dt class="text-[var(--fs-sm)] text-ink-3">{t("settings.about.platform")}</dt>
          <dd class="tnum bidi-ltr text-[var(--fs-base)] text-ink-1">{info.platform}</dd>
        </div>
        <div class="flex flex-col gap-0.5">
          <dt class="text-[var(--fs-sm)] text-ink-3">{t("settings.about.dataDir")}</dt>
          <dd class="break-all text-[var(--fs-sm)] text-ink-1" dir="ltr">{info.data_dir}</dd>
        </div>
      </dl>
    {:else if infoError !== null}
      <p class="mt-[var(--sp-4)] text-[var(--fs-sm)] text-ink-3">{t("common.loading")}</p>
    {/if}
  </Card>
</div>

<style>
  /* The accent swatches read their colour from the preset's own token rather than a literal,
     so adding a preset to settings.ts lights up here with no extra CSS. */
  [data-accent="green"] { --swatch: #2f6b4f; }
  [data-accent="indigo"] { --swatch: #3b4cca; }
  [data-accent="plum"] { --swatch: #7a3b69; }
  [data-accent="terracotta"] { --swatch: #b4552f; }
  [data-accent="ocean"] { --swatch: #1f6a8a; }
  [data-accent="blue"] { --swatch: #1f6fd6; }
  [data-accent="gold"] { --swatch: #8a6a1f; }
</style>
