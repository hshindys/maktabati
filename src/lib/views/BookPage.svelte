<script lang="ts">
  import {
    ArrowLeft,
    ArrowRight,
    BookOpen,
    ExternalLink,
    FileText,
    FolderOpen,
    ImageDown,
    ImagePlus,
    Paperclip,
    Pencil,
    Plus,
    Quote as QuoteIcon,
    Search,
    StickyNote,
    Trash2,
    TriangleAlert,
  } from "@lucide/svelte";
  import { onMount } from "svelte";
  import { ask } from "@tauri-apps/plugin-dialog";
  import { invoke } from "@tauri-apps/api/core";

  import {
    attachFile,
    createNotePage,
    deleteBook,
    deleteFile,
    deleteNotePage,
    deleteQuote,
    getBookDetail,
    getEvaluation,
    listAuthors,
    listBookQuotes,
    listCategories,
    listFiles,
    listNotePages,
    listPublishers,
    listSeries,
    listTags,
    openFile,
    removeCover,
    fetchCover,
    revealFile,
    setBookStatus,
    setBookPage,
    setCover,
    saveEvaluation,
  } from "../api";
  import Button from "../components/Button.svelte";
  import Card from "../components/Card.svelte";
  import BookCover from "../components/BookCover.svelte";
  import EmptyState from "../components/EmptyState.svelte";
  import Field from "../components/Field.svelte";
  import Modal from "../components/Modal.svelte";
  import ProgressBar from "../components/ProgressBar.svelte";
  import Stars from "../components/Stars.svelte";
  import { direction, locale, translatorFor, type MessageKey } from "../i18n";
  import { fileName, pickFiles, pickImage } from "../pickFile";
  import { messageFor } from "../errors";
  import { toast } from "../toast";
  import { formatDate, formatNumber, type DigitStyle } from "../format";
  import { preferences } from "../settings";
  import { go, route } from "../router";
  import BookEdit from "./BookEdit.svelte";
  import QuoteEdit from "./QuoteEdit.svelte";
  import type {
    AppErrorDto,
    Author,
    AuthorCredit,
    Book,
    BookDetail,
    BookEvaluation,
    BookFile,
    BookFormat,
    BookSource,
    Category,
    Condition,
    FileKind,
    NotePage,
    Publisher,
    Quote,
    ReadingStatus,
    ReviewInput,
    RubricScoreInput,
    Series,
    StorageMode,
    Tag,
  } from "@/bindings";

  /**
   * Book page — one book, seven tabs (docs/04-ux-design.md §4.3).
   *
   * This is the screen a library without it cannot honestly call a library: every row in the
   * browser used to be a dead end (P1-6). `book_detail` already returns the book and its
   * author credits in one call, so the page asks once and resolves names from the catalogue
   * lists rather than issuing a query per relation — the difference between one round trip
   * and five on a 50k-book machine.
   *
   * Two tabs behave differently on purpose: quotes have a real chain now (repo → commands →
   * this tab), loaded when their tab opens like the files tab below. Notes still have no
   * backend and render their designed empty state with a "later milestone" note rather than a
   * fake list, because a placeholder that pretends to hold data is worse than one that says
   * it is empty.
   *
   * The files tab is the exception: `book_files` and `repo::file` exist, so it lists real
   * attachments, opens them with the system handler, and asks before removing one. It loads
   * when the tab opens rather than with the page — a book page is opened far more often than
   * its attachments are looked at.
   */

  type TabKey = "overview" | "details" | "reading" | "organize" | "notes" | "quotes" | "files";

  const TABS: Array<{ key: TabKey; icon: typeof StickyNote; labelKey: MessageKey }> = [
    { key: "overview", icon: StickyNote, labelKey: "book.tab.overview" },
    { key: "details", icon: FileText, labelKey: "book.tab.details" },
    { key: "reading", icon: StickyNote, labelKey: "book.tab.reading" },
    { key: "organize", icon: StickyNote, labelKey: "book.tab.organize" },
    { key: "notes", icon: StickyNote, labelKey: "book.tab.notes" },
    { key: "quotes", icon: QuoteIcon, labelKey: "book.tab.quotes" },
    { key: "files", icon: FileText, labelKey: "book.tab.files" },
  ];

  let t = $derived(translatorFor($locale));
  let digits = $derived<DigitStyle>($preferences.digits);
  let id = $derived($route.params.id ?? "");

  let detail = $state<BookDetail | null>(null);
  let evaluation = $state<BookEvaluation | null>(null);
  let evaluationError = $state<AppErrorDto | null>(null);
  let evaluationSaving = $state(false);
  let reviewBody = $state("");
  let reviewRating = $state<number | null>(null);
  let rubricValues = $state<Record<string, string>>({});
  let rubricNotes = $state<Record<string, string>>({});
  let loadError = $state<AppErrorDto | null>(null);
  let missing = $state(false);
  let loading = $state(true);
  let tab = $state<TabKey>("overview");

  // The catalogue lists, loaded with the book so names resolve in the same paint. In a
  // browser preview these all fail with `shell.unavailable` and the maps stay empty.
  let authors = $state<Author[]>([]);
  let categories = $state<Category[]>([]);
  let tags = $state<Tag[]>([]);
  let publishers = $state<Publisher[]>([]);
  let seriesList = $state<Series[]>([]);

  const SCORE_VALUES = Array.from({ length: 11 }, (_, index) => index);
  const criterionName = (criterion: BookEvaluation["criteria"][number]) =>
    $locale === "ar" ? criterion.name_ar : criterion.name_en;
  const criterionDescription = (criterion: BookEvaluation["criteria"][number]) =>
    $locale === "ar" ? criterion.description_ar : criterion.description_en;

  async function load(): Promise<void> {
    if (id.length === 0) {
      loading = false;
      missing = true;
      return;
    }
    loading = true;
    missing = false;
    loadError = null;
    detail = null;

    const [d, a, c, tg, p, s, ev] = await Promise.all([
      getBookDetail(id),
      listAuthors(),
      listCategories(),
      listTags(),
      listPublishers(),
      listSeries(),
      getEvaluation(id),
    ]);

    if (a.status === "ok") authors = a.data;
    if (c.status === "ok") categories = c.data;
    if (tg.status === "ok") tags = tg.data;
    if (p.status === "ok") publishers = p.data;
    if (s.status === "ok") seriesList = s.data;

    if (d.status === "ok") {
      detail = d.data;
    } else if (d.error.code === "storage.not_found") {
      missing = true;
    } else {
      loadError = d.error;
    }
    if (d.status === "ok" && ev.status === "ok") {
      evaluation = ev.data;
      evaluationError = null;
      reviewBody = ev.data.review?.body ?? "";
      reviewRating = ev.data.review?.rating ?? d.data.book.rating;
      rubricValues = Object.fromEntries(
        ev.data.scores.map((score) => [score.criterion_id, String(score.score)]),
      );
      rubricNotes = Object.fromEntries(
        ev.data.scores.map((score) => [score.criterion_id, score.note ?? ""]),
      );
    } else if (d.status === "ok" && ev.status === "error") {
      evaluation = null;
      if (ev.error.code !== "shell.unavailable") evaluationError = ev.error;
    }
    loading = false;
  }

  onMount(() => void load());

  async function saveReviewAndRubric(): Promise<void> {
    if (evaluationSaving || evaluation === null || id.length === 0) return;
    const review: ReviewInput = {
      rating: reviewRating,
      body: reviewBody.trim().length === 0 ? null : reviewBody,
    };
    const scores: RubricScoreInput[] = evaluation.criteria.map((criterion) => {
      const value = rubricValues[criterion.id] ?? "";
      const note = rubricNotes[criterion.id]?.trim() ?? "";
      return {
        criterion_id: criterion.id,
        score: value.length === 0 ? null : Number(value),
        note: note.length === 0 ? null : note,
      };
    });
    evaluationSaving = true;
    const result = await saveEvaluation(id, review, scores);
    if (result.status === "ok") {
      evaluation = result.data;
      evaluationError = null;
      reviewBody = result.data.review?.body ?? "";
      rubricValues = Object.fromEntries(
        result.data.scores.map((score) => [score.criterion_id, String(score.score)]),
      );
      rubricNotes = Object.fromEntries(
        result.data.scores.map((score) => [score.criterion_id, score.note ?? ""]),
      );
      if (detail !== null) {
        detail = { ...detail, book: { ...detail.book, rating: reviewRating } };
      }
      toast.success(t("toast.saved"));
    } else {
      toast.error(messageFor(result.error, t));
    }
    evaluationSaving = false;
  }

  // ── Edit and delete the book itself ────────────────────────────────────────────────────
  //
  // `book_update`/`book_delete` exist and are tested; the page is the place the user looks
  // for them. Delete walks the same native-confirm path an attachment delete does — the
  // whole record (quotes, notes, files) goes with the book and only a confirm stands guard.

  let editOpen = $state(false);
  let bookDeleting = false;

  async function removeBook(): Promise<void> {
    if (bookDeleting || detail === null) return;
    let confirmed = false;
    try {
      confirmed = await ask(t("book.deleteConfirm"), { kind: "warning" });
    } catch {
      return; // no shell — a preview has nothing to delete
    }
    if (!confirmed) return;
    bookDeleting = true;
    try {
      const res = await deleteBook(id);
      if (res.status === "ok") {
        toast.success(t("toast.bookDeleted"));
        go("/library");
      } else {
        toast.error(messageFor(res.error, t));
      }
    } finally {
      bookDeleting = false;
    }
  }

  // ── Quick status and cover — the two one-tap actions the header drives ─────────────────
  //
  // The edit modal can change the status too, but "mark as read" is the tap a user makes
  // most, so it gets a control without opening a modal: `book_status_set` touches only
  // `reading_status` and cannot clobber what a modal might still be holding. The cover
  // buttons complement it: `cover_set` copies the picked file into the library, so the
  // image survives the original being deleted, and both actions update the local detail
  // in place instead of refetching the page.

  let coverBusy = $state(false);

  /** Replace `detail` with the fresh book a mutation returned, keeping the page's lists. */
  function applyBook(next: Book): void {
    detail = detail === null ? detail : { ...detail, book: next };
  }

  async function quickStatus(status: ReadingStatus): Promise<void> {
    if (detail === null) return;
    const res = await setBookStatus(id, status);
    if (res.status === "ok") {
      applyBook(res.data);
      toast.success(t("toast.statusUpdated"));
    } else {
      toast.error(messageFor(res.error, t));
    }
  }

  // ── Quick page entry — "I'm on page N" while reading ──────────────────────────────────
  //
  // The edit modal never exposes `current_page`, so before this the only way to record
  // where you are was not to: `book_page_set` takes the page alone (never a full
  // `BookInput`) and the domain derives `progress_pct` from it, so a mid-chapter save
  // cannot clobber a form open elsewhere. The draft is a *string* because an empty
  // field has to mean "clear it", not a premature 0, and it re-syncs from storage only
  // when storage itself changed — typing is never overwritten by a refetch.

  let pageDraft = $state("");
  let pageBusy = $state(false);
  let lastSyncedPage: number | null | undefined = undefined;

  $effect(() => {
    const stored = detail?.book.current_page;
    if (stored !== lastSyncedPage) {
      lastSyncedPage = stored;
      pageDraft = stored === null || stored === undefined ? "" : String(stored);
    }
  });

  async function savePage(): Promise<void> {
    if (detail === null || pageBusy) return;
    const raw = pageDraft.trim();
    let page: number | null = null;
    if (raw.length > 0) {
      const parsed = Number(raw);
      if (!Number.isInteger(parsed) || parsed < 0) {
        toast.error(t("book.page.invalid"));
        return;
      }
      page = parsed;
    }
    pageBusy = true;
    try {
      const res = await setBookPage(id, page);
      if (res.status === "ok") {
        applyBook(res.data);
        toast.success(t("toast.pageUpdated"));
      } else {
        toast.error(messageFor(res.error, t));
      }
    } finally {
      pageBusy = false;
    }
  }

  async function pickCover(): Promise<void> {
    if (detail === null || coverBusy) return;
    const path = await pickImage(t("book.cover.pick.title"), t("book.cover.pick.filter"));
    if (path === null) return; // cancelled, or a preview with no shell
    coverBusy = true;
    try {
      const res = await setCover(id, path);
      if (res.status === "ok") {
        applyBook(res.data);
        toast.success(t("toast.coverUpdated"));
      } else {
        toast.error(messageFor(res.error, t));
      }
    } finally {
      coverBusy = false;
    }
  }

  async function removeBookCover(): Promise<void> {
    if (detail === null || coverBusy) return;
    let confirmed = false;
    try {
      confirmed = await ask(t("book.cover.removeConfirm"), { kind: "warning" });
    } catch {
      return; // no shell — a preview has no cover to remove
    }
    if (!confirmed) return;
    coverBusy = true;
    try {
      const res = await removeCover(id);
      if (res.status === "ok") {
        applyBook(res.data);
        toast.success(t("toast.coverRemoved"));
      } else {
        toast.error(messageFor(res.error, t));
      }
    } finally {
      coverBusy = false;
    }
  }

  // Grab the cover from the internet by the book's ISBN (Open Library, then Google
  // Books). A miss (`ok(null)`) is an *answer*, not a failure: both providers responded
  // and neither had this edition, which deserves its own toast, not a generic error.
  async function grabCover(): Promise<void> {
    if (detail === null || coverBusy) return;
    coverBusy = true;
    try {
      const res = await fetchCover(id);
      if (res.status === "ok") {
        if (res.data !== null) {
          applyBook(res.data);
          toast.success(t("toast.coverFetched"));
        } else {
          toast.info(t("toast.coverNoneFound"));
        }
      } else {
        toast.error(messageFor(res.error, t));
      }
    } finally {
      coverBusy = false;
    }
  }

  // ── Search the cover online — the assist when every catalog API runs dry ───────────────
  //
  // The bulk chain (Open Library, Google Books, Internet Archive) can exhaust itself with
  // no answer — Arabic-market editions with no ISBN and often no credited author are
  // largely invisible to every catalog API. Rather than a dead end, the page offers
  // one-tap searches in a real browser (Google Images for pictures, Goodreads for the
  // record); the operator picks an image there and drops it with "Add cover image".
  // `plugin:opener|open_url` is already granted in the capability list.
  async function searchCoverOnline(engine: "google" | "goodreads"): Promise<void> {
    if (detail === null) return;
    const title = detail.book.title;
    const firstAuthor = detail.authors.length > 0 ? authorName(detail.authors[0]) : "";
    const q = firstAuthor.length > 0 ? `${title} ${firstAuthor}` : title;
    const url =
      engine === "google"
        ? `https://www.google.com/search?q=${encodeURIComponent(q)}&udm=2`
        : `https://www.goodreads.com/search?q=${encodeURIComponent(q)}`;
    try {
      await invoke("plugin:opener|open_url", { url });
    } catch {
      toast.error(t("error.shell.invoke_failed"));
    }
  }

  // ── Attachments ────────────────────────────────────────────────────────────────────────
  //
  // Loaded on demand when the files tab opens, and re-read by both mutating paths. A failed
  // read leaves the list alone and says why in a toast; a half-updated list is worse than an
  // empty one, because it looks like the truth.

  let files = $state<BookFile[]>([]);
  let filesLoading = $state(false);
  let filesFailed = $state(false);
  let fileMode = $state<StorageMode>("copy");
  let picking = $state(false);
  let deleting = $state(false);

  async function reloadFiles(): Promise<void> {
    const res = await listFiles(id);
    if (res.status === "ok") {
      files = res.data;
      filesFailed = false;
      return;
    }
    filesFailed = true;
    toast.error(messageFor(res.error, t));
  }

  $effect(() => {
    // `tab` and `id` are the only inputs, so switching tabs and changing book both re-run
    // the query; the cleanup cancels the response from the tab the user just left.
    if (tab !== "files" || id.length === 0) return;
    let cancelled = false;
    filesLoading = true;
    listFiles(id).then((res) => {
      if (cancelled) return;
      filesLoading = false;
      files = res.status === "ok" ? res.data : [];
      filesFailed = res.status !== "ok";
    });
    return () => {
      cancelled = true;
    };
  });

  /** The label a `FileKind` renders as — the kind's own vocabulary, not the book format's. */
  const kindLabel = (kind: FileKind): string => t(`wizard.fileKind.${kind}` as MessageKey);

  async function attachPicked(): Promise<void> {
    if (picking || id.length === 0) return;
    picking = true;
    try {
      const picked = await pickFiles(t("book.files.add"), {
        books: t("wizard.files.filterBooks"),
        audio: t("wizard.files.filterAudio"),
      });
      if (picked === null) return;
      // `copy` mode stores bytes, not the source path, so the only thing to compare is the
      // name. A second copy of the same file would come back as a duplicate the user never
      // asked for.
      const known = new Set(files.map((f) => f.original_name.toLocaleLowerCase()));
      const fresh = picked.filter((f) => !known.has(fileName(f.path).toLocaleLowerCase()));
      if (fresh.length === 0) return;

      let attached = 0;
      const failed: string[] = [];
      for (const file of fresh) {
        const res = await attachFile(id, file.kind, fileMode, file.path, null, null);
        if (res.status === "ok") attached += 1;
        else failed.push(`${fileName(file.path)}: ${messageFor(res.error, t)}`);
      }
      if (attached > 0) toast.success(t("toast.attached"));
      if (failed.length > 0) toast.error(failed.join(" · "));
      await reloadFiles();
    } finally {
      picking = false;
    }
  }

  async function removeFile(row: BookFile): Promise<void> {
    if (deleting) return;
    // A native question, not an undo affordance: removing an attachment can discard the only
    // copy of some bytes, and the OS dialog is the one place that is taken seriously.
    let confirmed = false;
    try {
      confirmed = await ask(t("book.files.deleteConfirm"), { kind: "warning" });
    } catch {
      return; // no shell — a preview has nothing to delete
    }
    if (!confirmed) return;

    deleting = true;
    try {
      const res = await deleteFile(row.id);
      toast[res.status === "ok" ? "success" : "error"](
        res.status === "ok" ? t("toast.deleted") : messageFor(res.error, t),
      );
      await reloadFiles();
    } finally {
      deleting = false;
    }
  }

  /** Open and reveal go through the commands, which resolve the stored path from the row. */
  async function openAttachment(row: BookFile): Promise<void> {
    const res = await openFile(row.id);
    if (res.status !== "ok") toast.error(messageFor(res.error, t));
  }

  async function revealAttachment(row: BookFile): Promise<void> {
    const res = await revealFile(row.id);
    if (res.status !== "ok") toast.error(messageFor(res.error, t));
  }

  // ── Quotes ─────────────────────────────────────────────────────────────────────────────
  //
  // Same shape as the attachments block: loaded when the tab opens, re-read by both
  // mutating paths, and a native confirm before the destructive one. `quote_create` needs a
  // book id, which this page already owns — that is why a quote is added here and not from
  // the browser.

  let quotes = $state<Quote[]>([]);
  let quotesEditing = $state<Quote | null>(null);
  let quoteEditorOpen = $state(false);
  let quoteWorking = $state(false);

  async function reloadQuotes(): Promise<void> {
    const res = await listBookQuotes(id);
    if (res.status === "ok") quotes = res.data;
    else toast.error(messageFor(res.error, t));
  }

  $effect(() => {
    // Same discipline as the files tab above: run when the tab opens, cancel stale answers.
    if (tab !== "quotes" || id.length === 0) return;
    let cancelled = false;
    listBookQuotes(id).then((res) => {
      if (cancelled) return;
      if (res.status === "ok") quotes = res.data;
      else toast.error(messageFor(res.error, t));
    });
    return () => {
      cancelled = true;
    };
  });

  function openQuoteEditor(row: Quote | null): void {
    quotesEditing = row;
    quoteEditorOpen = true;
  }

  async function removeQuote(row: Quote): Promise<void> {
    if (quoteWorking) return;
    let confirmed = false;
    try {
      confirmed = await ask(t("book.quotes.deleteConfirm"), { kind: "warning" });
    } catch {
      return; // no shell — a preview has nothing to delete
    }
    if (!confirmed) return;
    quoteWorking = true;
    try {
      const res = await deleteQuote(row.id);
      toast[res.status === "ok" ? "success" : "error"](
        res.status === "ok" ? t("toast.quoteDeleted") : messageFor(res.error, t),
      );
      await reloadQuotes();
    } finally {
      quoteWorking = false;
    }
  }

  // ── Notes ──────────────────────────────────────────────────────────────────────────────
  //
  // Same shape as the quotes block: loaded when the tab opens, re-read by both mutating
  // paths. A note page anchors to this book at creation (`book_id` binds for its life);
  // the editor at `/notes/:pageId` owns everything after that — this tab is the front
  // door: list, open, add, remove.

  let notePages = $state<NotePage[]>([]);
  let noteWorking = $state(false);
  let noteEditorOpen = $state(false);
  let noteSaving = $state(false);
  let noteTitle = $state("");
  let noteFormError = $state<string | null>(null);

  $effect(() => {
    // Same discipline as the quotes tab above: run when the tab opens, cancel stale answers.
    if (tab !== "notes" || id.length === 0) return;
    let cancelled = false;
    listNotePages(id).then((res) => {
      if (cancelled) return;
      if (res.status === "ok") notePages = res.data;
      else toast.error(messageFor(res.error, t));
    });
    return () => {
      cancelled = true;
    };
  });

  function openNoteEditor(row: NotePage): void {
    go(`/notes/${row.id}`);
  }

  async function addNotePage(): Promise<void> {
    if (noteSaving || detail === null) return;
    noteSaving = true;
    noteFormError = null;
    try {
      const res = await createNotePage({
        title: noteTitle.trim(),
        icon: null,
        book_id: detail.book.id,
        parent_page_id: null,
        is_pinned: false,
      });
      if (res.status === "ok") {
        noteEditorOpen = false;
        toast.success(t("toast.saved"));
        go(`/notes/${res.data.id}`);
        return;
      }
      noteFormError = messageFor(res.error, t);
    } finally {
      noteSaving = false;
    }
  }

  async function removeNotePage(row: NotePage): Promise<void> {
    if (noteWorking) return;
    let confirmed = false;
    try {
      const pageName = row.title.trim().length > 0 ? row.title : t("notes.untitled");
      confirmed = await ask(t("notes.deleteConfirm", { name: pageName }), { kind: "warning" });
    } catch {
      return; // no shell — a preview has nothing to delete
    }
    if (!confirmed) return;
    noteWorking = true;
    try {
      const res = await deleteNotePage(row.id);
      toast[res.status === "ok" ? "success" : "error"](
        res.status === "ok" ? t("toast.deleted") : messageFor(res.error, t),
      );
      if (res.status === "ok") notePages = notePages.filter((p) => p.id !== row.id);
    } finally {
      noteWorking = false;
    }
  }

  /** The colour dot's Tailwind classes — one per domain value, named in `@theme`. */
  const COLOR_CLASS: Record<Quote["color"], string> = {
    yellow: "bg-quote-yellow",
    green: "bg-quote-green",
    blue: "bg-quote-blue",
    pink: "bg-quote-pink",
    red: "bg-quote-red",
    purple: "bg-quote-purple",
  };

  // ── Name resolution ────────────────────────────────────────────────────────────────────
  //
  // Ids arrive from `book_detail`; names come from the lists. An id with no row behind it
  // (a deleted author whose credit somehow survived) shows the id rather than vanishing,
  // so a broken relation is visible instead of silent.

  let authorById = $derived(new Map(authors.map((a) => [a.id, a])));
  let publisherById = $derived(new Map(publishers.map((p) => [p.id, p])));
  let seriesById = $derived(new Map(seriesList.map((s) => [s.id, s])));
  let categoryById = $derived(new Map(categories.map((c) => [c.id, c])));
  let tagById = $derived(new Map(tags.map((tg) => [tg.id, tg])));

  const authorName = (credit: AuthorCredit) => authorById.get(credit.author_id)?.name ?? credit.author_id.slice(0, 8);
  const publisherName = (pid: string | null) => (pid === null ? null : (publisherById.get(pid)?.name ?? pid.slice(0, 8)));
  const seriesName = (sid: string | null) => (sid === null ? null : (seriesById.get(sid)?.name ?? sid.slice(0, 8)));
  /** Categories carry both names; the active locale picks one. */
  const categoryName = (c: Category) => ($locale === "ar" ? c.name_ar : c.name_en);
  const tagName = (tid: string) => tagById.get(tid)?.name ?? tid.slice(0, 8);

  /** `role` only renders when it is not the plain author credit — that is the default. */
  const roleSuffix = (credit: AuthorCredit) => (credit.role === "author" ? "" : ` — ${t(`role.${credit.role}`)}`);

  // ── Formatters ────────────────────────────────────────────────────────────────────────

  const num = (v: number) => formatNumber(v, { digits });
  const dateOf = (ms: number) => formatDate(ms, $locale, $preferences.calendar, digits);
  const formatLabel = (f: BookFormat) => t(`wizard.format.${f}`);
  const statusLabel = (s: ReadingStatus) => t(`status.${s}`);
  /** The five statuses, in display order — the quick and edit selects share one order. */
  const STATUSES: ReadingStatus[] = ["to_read", "reading", "finished", "paused", "abandoned"];
  const conditionLabel = (c: Condition) => t(`condition.${c}`);
  const sourceLabel = (s: BookSource) => t(`source.${s}`);
  /** Price is stored in minor units; only render it when both halves are present. */
  function priceOf(minor: number | null, currency: string | null): string | null {
    if (minor === null || currency === null) return null;
    return `${num(minor / 100)} ${currency}`;
  }

  // ── Tab keyboard model ────────────────────────────────────────────────────────────────
  //
  // Arrow keys walk the tablist in *visual* order, so RTL flips the mapping: the first tab
  // sits on the right, and ← moves toward the end of the list.

  let tablist = $state<HTMLDivElement | null>(null);

  function onTablistKeydown(e: KeyboardEvent): void {
    const order = TABS.map((x) => x.key);
    const current = order.indexOf(tab);
    const rtl = $direction === "rtl";
    let next: number;
    switch (e.key) {
      case "ArrowRight":
        next = rtl ? current - 1 : current + 1;
        break;
      case "ArrowLeft":
        next = rtl ? current + 1 : current - 1;
        break;
      case "Home":
        next = 0;
        break;
      case "End":
        next = order.length - 1;
        break;
      default:
        return;
    }
    e.preventDefault();
    const clamped = Math.min(order.length - 1, Math.max(0, next));
    const key = order[clamped] ?? "overview";
    tab = key;
    tablist?.querySelector<HTMLButtonElement>(`[data-tab="${key}"]`)?.focus();
  }

  /** The back arrow points the way the language reads. */
  let BackIcon = $derived($direction === "rtl" ? ArrowRight : ArrowLeft);
</script>

{#snippet fact(label: string, value: string, ltr = false)}
  <!-- The cell inherits the page direction, so label and value align on the same edge.
       `dir="auto"` is wrong here: Arabic-Indic digits are bidi class *AN*, not a strong
       direction, so a year resolved to LTR and slid to the opposite edge from its label.
       Genuinely LTR content (ISBNs, codes) is isolated per docs/04 §7.5 instead. -->
  <div class="flex flex-col gap-0.5">
    <dt class="text-[var(--fs-sm)] text-ink-3">{label}</dt>
    <dd class="bidi-auto text-[var(--fs-base)] text-ink-1">
      {#if ltr}<span class="bidi-ltr tnum">{value}</span>{:else}{value}{/if}
    </dd>
  </div>
{/snippet}

{#snippet chip(label: string)}
  <span class="bidi-auto rounded-[var(--r-full)] border border-border-2 bg-surface-2 px-2.5 py-0.5 text-[var(--fs-sm)] text-ink-2">
    {label}
  </span>
{/snippet}

{#snippet sectionTitle(text: string)}
  <h2 class="mb-[var(--sp-3)] text-[var(--fs-md)] font-semibold text-ink-1">{text}</h2>
{/snippet}

{#snippet pageEntry(book: Book)}
  <!-- "I'm on page N" — the one control the whole page is missing for a reader who
       wants to record where they are. It is rendered in both places progress is
       discussed (overview card and reading tab), submits on Enter as well as on the
       button, accepts an empty field as "clear it", and leaves the acceptable range
       to the store: a page past the end comes back as `validation.out_of_range`
       instead of being silently clamped to a page the reader is not on. -->
  <form
    class="flex flex-wrap items-end gap-[var(--sp-3)]"
    onsubmit={(event) => {
      event.preventDefault();
      void savePage();
    }}
  >
    <label class="flex flex-col gap-1 text-[var(--fs-sm)] text-ink-2">
      {t("book.currentPage")}
      <input
        type="text"
        inputmode="numeric"
        bind:value={pageDraft}
        dir="ltr"
        aria-describedby="page-entry-hint"
        class="tnum h-9 w-24 rounded-[var(--r-md)] border border-border-2 bg-surface-0 px-[var(--sp-3)] text-ink-1 outline-none focus:border-accent"
      />
    </label>
    {#if book.page_count !== null}
      <span class="pb-2 text-[var(--fs-sm)] text-ink-3">
        {t("book.pageOf", { total: num(book.page_count) })}
      </span>
    {/if}
    <Button
      type="button"
      variant="primary"
      size="sm"
      loading={pageBusy}
      class="mb-0.5"
      onclick={() => void savePage()}
    >
      {t("common.save")}
    </Button>
  </form>
  <p id="page-entry-hint" class="mt-[var(--sp-2)] text-[var(--fs-sm)] text-ink-3">
    {t("book.page.hint")}
  </p>
{/snippet}

<div class="mx-auto flex max-w-5xl flex-col gap-[var(--sp-5)] px-[var(--sp-6)] py-[var(--sp-5)]">
  <!-- Breadcrumb back to the browser. A real link, so Back in the rail and Back in the
       keyboard both work without a handler. -->
  <a
    href="#/library"
    class="inline-flex w-fit items-center gap-[var(--sp-2)] rounded-[var(--r-md)] text-[var(--fs-sm)] text-ink-2 transition-colors hover:text-ink-1"
  >
    <BackIcon class="size-4" strokeWidth={1.75} />
    {t("book.section")}
  </a>

  {#if loading}
    <div class="flex gap-[var(--sp-5)]">
      <div class="h-[19rem] w-[12.7rem] shrink-0 animate-pulse rounded-[var(--r-lg)] border border-border-1 bg-surface-2"></div>
      <div class="flex flex-1 flex-col gap-[var(--sp-3)]">
        <div class="h-8 w-2/3 animate-pulse rounded-[var(--r-md)] bg-surface-2"></div>
        <div class="h-4 w-1/3 animate-pulse rounded-[var(--r-sm)] bg-surface-2"></div>
        <div class="mt-[var(--sp-3)] h-24 w-full animate-pulse rounded-[var(--r-lg)] bg-surface-2"></div>
      </div>
    </div>
  {:else if missing}
    <EmptyState
      title={t("book.notFound.title")}
      body={t("book.notFound.body")}
      actionLabel={t("book.section")}
      onaction={() => (window.location.hash = "/library")}
    />
  {:else if loadError}
    <Card>
      <div role="alert" class="flex flex-col items-start gap-[var(--sp-3)]">
        <div class="flex items-center gap-2 text-[var(--fs-md)] font-semibold text-danger">
          <TriangleAlert class="size-5 no-mirror" strokeWidth={2} />
          {t("book.loadFailed")}
        </div>
        <p class="text-[var(--fs-base)] text-ink-2" dir="auto">{messageFor(loadError, t)}</p>
        <Button onclick={() => void load()}>{t("common.retry")}</Button>
      </div>
    </Card>
  {:else if detail === null}
    <!-- No book and no error: only reachable in a browser preview, where every command
         resolves to "no shell". Say so instead of inventing a book. -->
    <EmptyState title={t("book.preview.title")} body={t("book.preview.body")} />
  {:else}
    {@const book = detail.book}
    <!-- Header: cover, title block, status and rating. -->
    <header class="flex flex-wrap items-start gap-[var(--sp-5)]">
      <!-- The cover: the real image when the book has one, the generated spine otherwise.
           The pick/remove buttons live on the cover itself and stay visible while focused
           (`focus-within`), not hover-only — a keyboard or touch user must reach them. -->
      <div class="group relative shrink-0">
        <BookCover
          title={book.title}
          language={book.language_code}
          coverPath={book.cover_path}
          height={280}
        />
        <div
          class="absolute inset-x-0 bottom-0 flex justify-center gap-1.5 pb-[var(--sp-2)] opacity-0 transition-opacity group-focus-within:opacity-100 group-hover:opacity-100"
        >
          <button
            type="button"
            aria-label={book.cover_path === null ? t("book.cover.set") : t("book.cover.replace")}
            title={book.cover_path === null ? t("book.cover.set") : t("book.cover.replace")}
            onclick={() => void pickCover()}
            class="inline-flex items-center justify-center rounded-[var(--r-md)] border border-border-2 bg-surface-1 p-2 text-ink-2 transition-colors hover:text-ink-1"
          >
            <ImagePlus class="size-4 no-mirror" strokeWidth={1.75} />
          </button>
          {#if book.cover_path !== null}
            <button
              type="button"
              aria-label={t("book.cover.remove")}
              title={t("book.cover.remove")}
              onclick={() => void removeBookCover()}
              class="inline-flex items-center justify-center rounded-[var(--r-md)] border border-border-2 bg-surface-1 p-2 text-ink-2 transition-colors hover:border-danger/50 hover:text-danger"
            >
              <Trash2 class="size-4 no-mirror" strokeWidth={1.75} />
            </button>
          {/if}
          <button
            type="button"
            disabled={coverBusy}
            aria-label={t("book.cover.fetch")}
            title={t("book.cover.fetch")}
            onclick={() => void grabCover()}
            class="inline-flex items-center justify-center rounded-[var(--r-md)] border border-border-2 bg-surface-1 p-2 text-ink-2 transition-colors hover:text-ink-1 disabled:opacity-50"
          >
            <ImageDown class="size-4 no-mirror" strokeWidth={1.75} />
          </button>
          {#if book.cover_path === null}
            <!-- The catalog chain answers "no" for some editions — most often Arabic-market
                 books with no ISBN. When it does, these open the same search in a real
                 browser (opener plugin): pick a picture there, then use the pick button. -->
            <button
              type="button"
              aria-label={t("book.cover.searchImages")}
              title={t("book.cover.searchImages")}
              onclick={() => void searchCoverOnline("google")}
              class="inline-flex items-center justify-center rounded-[var(--r-md)] border border-border-2 bg-surface-1 p-2 text-ink-2 transition-colors hover:text-ink-1"
            >
              <Search class="size-4 no-mirror" strokeWidth={1.75} />
            </button>
            <button
              type="button"
              aria-label={t("book.cover.searchGoodreads")}
              title={t("book.cover.searchGoodreads")}
              onclick={() => void searchCoverOnline("goodreads")}
              class="inline-flex items-center justify-center rounded-[var(--r-md)] border border-border-2 bg-surface-1 p-2 text-ink-2 transition-colors hover:text-ink-1"
            >
              <BookOpen class="size-4 no-mirror" strokeWidth={1.75} />
            </button>
          {/if}
        </div>
      </div>

      <div class="flex min-w-[16rem] flex-1 flex-col gap-[var(--sp-3)]">
        <div class="flex items-start justify-between gap-[var(--sp-3)]">
          <div class="min-w-0">
            <h1 class="bidi-auto text-[var(--fs-2xl)] font-semibold leading-tight" dir="auto">
              {book.title}
            </h1>
            {#if book.subtitle !== null}
              <p class="bidi-auto mt-1 text-[var(--fs-lg)] font-light text-ink-2" dir="auto">{book.subtitle}</p>
            {/if}
            {#if book.original_title !== null}
              <p class="bidi-auto mt-1 text-[var(--fs-base)] text-ink-3" dir="auto">
                {t("book.originalTitle")}: {book.original_title}
              </p>
            {/if}
          </div>

          <!-- Edit and delete live in the header: the two actions a book page is looked
               for, next to the row that names the book. -->
          <div class="flex shrink-0 items-center gap-1.5">
            <button
              type="button"
              aria-label={t("book.edit")}
              title={t("book.edit")}
              onclick={() => (editOpen = true)}
              class="inline-flex items-center justify-center rounded-[var(--r-md)] border border-border-2 bg-surface-1 p-2 text-ink-2 transition-colors hover:border-border-2 hover:text-ink-1"
            >
              <Pencil class="size-4 no-mirror" strokeWidth={1.75} />
            </button>
            <button
              type="button"
              aria-label={t("book.delete")}
              title={t("book.delete")}
              onclick={() => void removeBook()}
              class="inline-flex items-center justify-center rounded-[var(--r-md)] border border-border-2 bg-surface-1 p-2 text-ink-2 transition-colors hover:border-danger/50 hover:text-danger"
            >
              <Trash2 class="size-4 no-mirror" strokeWidth={1.75} />
            </button>
          </div>
        </div>

        {#if detail.authors.length > 0}
          <p class="bidi-auto text-[var(--fs-base)] text-ink-2" dir="auto">
            {#each detail.authors as credit, i (credit.author_id + credit.role)}
              {#if i > 0}<span class="text-ink-3">، </span>{/if}
              <span class="font-medium text-ink-1">{authorName(credit)}</span><span class="text-ink-3">{roleSuffix(credit)}</span>
            {/each}
          </p>
        {/if}

        <div class="flex flex-wrap items-center gap-[var(--sp-3)]">
          <!-- The status doubles as the quick control: the tap a reader makes most is
               "mark as read", so sitting it in the badge row needs no modal round-trip.
               `book_status_set` touches only `reading_status`, never the edit form's
               fields. -->
          <label class="sr-only" for="quick-status">{t("book.quickStatus")}</label>
          <select
            id="quick-status"
            value={book.reading_status}
            onchange={(e) => void quickStatus(e.currentTarget.value as ReadingStatus)}
            class="h-8 cursor-pointer rounded-[var(--r-full)] border-none px-2.5 py-0.5 text-[var(--fs-sm)] font-medium outline-none focus:border-accent {book
              .reading_status === 'finished'
              ? 'bg-success-soft text-success'
              : book.reading_status === 'reading'
                ? 'bg-accent-soft text-accent-soft-ink'
                : 'bg-surface-2 text-ink-2'}"
          >
            {#each STATUSES as s (s)}
              <option value={s}>{t(`status.${s}` as MessageKey)}</option>
            {/each}
          </select>

          {#if book.rating !== null}
            <Stars value={book.rating} readonly size="md" label={t("book.rating.label")} />
          {/if}

          {#if book.progress_pct > 0}
            <span class="tnum bidi-ltr text-[var(--fs-sm)] text-ink-3">{num(book.progress_pct)}%</span>
          {/if}
        </div>

        <p class="bidi-auto text-[var(--fs-sm)] text-ink-3">
          {#if book.publication_year !== null}<span class="bidi-ltr">{num(book.publication_year)}</span> · {/if}
          {#if book.page_count !== null}<span class="bidi-ltr">{num(book.page_count)}</span> {t("book.pages")} · {/if}
          {formatLabel(book.format)}
          {#if publisherName(book.publisher_id) !== null} · {publisherName(book.publisher_id)}{/if}
        </p>

        <p class="bidi-auto text-[var(--fs-xs)] text-ink-3">
          {t("book.added")} {dateOf(book.created_at)}
          {#if book.updated_at !== book.created_at} · {t("book.updated")} {dateOf(book.updated_at)}{/if}
        </p>
      </div>
    </header>

    <!-- Tablist. Roving tabindex: one stop for the whole strip, arrows to walk it. The keys
         live on the buttons rather than the container because that is where focus is. -->
    <div
      class="flex gap-[var(--sp-1)] overflow-x-auto border-b border-border-1"
      role="tablist"
      aria-label={t("book.record")}
      bind:this={tablist}
    >
      {#each TABS as item (item.key)}
        <button
          type="button"
          role="tab"
          data-tab={item.key}
          id="tab-{item.key}"
          aria-selected={tab === item.key}
          aria-controls="panel-{item.key}"
          tabindex={tab === item.key ? 0 : -1}
          onclick={() => (tab = item.key)}
          onkeydown={onTablistKeydown}
          class="shrink-0 border-b-2 px-[var(--sp-4)] py-[var(--sp-3)] text-[var(--fs-base)] transition-colors {tab === item.key
            ? 'border-accent font-medium text-accent'
            : 'border-transparent text-ink-2 hover:text-ink-1'}"
        >
          {t(item.labelKey)}
        </button>
      {/each}
    </div>

    <div role="tabpanel" id="panel-{tab}" aria-labelledby="tab-{tab}" tabindex="-1" class="flex flex-col gap-[var(--sp-4)]">
      {#if tab === "overview"}
        <Card>
          {@render sectionTitle(t("book.description"))}
          {#if book.description !== null}
            <p class="bidi-auto whitespace-pre-wrap text-[var(--fs-base)] leading-relaxed text-ink-2" dir="auto">
              {book.description}
            </p>
          {:else}
            <p class="text-[var(--fs-base)] text-ink-3">{t("book.noDescription")}</p>
          {/if}
        </Card>

        <Card>
          {@render sectionTitle(t("book.progress"))}
          {#if book.progress_pct > 0 || book.current_page !== null}
            <ProgressBar value={book.progress_pct} label={t("book.progress")} showValue />
          {:else}
            <p class="text-[var(--fs-base)] text-ink-3">{t("book.progress.none")}</p>
          {/if}
          <!-- The page is a field the reader writes here, not a value only the edit
               form could ever have set — the bar above follows it. -->
          <div class="mt-[var(--sp-3)]">
            {@render pageEntry(book)}
          </div>
        </Card>

        <Card>
          {@render sectionTitle(t("book.record"))}
          <dl class="grid grid-cols-2 gap-[var(--sp-4)] sm:grid-cols-3">
            {@render fact(t("book.year"), book.publication_year === null ? "—" : num(book.publication_year), true)}
            {@render fact(t("book.pages"), book.page_count === null ? "—" : num(book.page_count), true)}
            {@render fact(t("book.format"), formatLabel(book.format))}
            {@render fact(t("book.language"), book.language_code, true)}
            {@render fact(t("book.publisher"), publisherName(book.publisher_id) ?? "—")}
            {@render fact(t("book.series"), seriesName(book.series_id) ?? "—")}
          </dl>
        </Card>
      {:else if tab === "details"}
        <Card>
          {@render sectionTitle(t("book.tab.details"))}
          <dl class="grid grid-cols-2 gap-[var(--sp-4)] sm:grid-cols-3">
            {@render fact(t("book.isbn10"), book.isbn10 ?? "—", true)}
            {@render fact(t("book.isbn13"), book.isbn13 ?? "—", true)}
            {@render fact(t("book.edition"), book.edition ?? "—")}
            {@render fact(t("book.seriesOrder"), book.series_order === null ? "—" : num(book.series_order), true)}
            {@render fact(t("book.source"), sourceLabel(book.source))}
            {@render fact(t("book.language"), book.language_code, true)}
          </dl>
        </Card>

        <Card>
          {@render sectionTitle(t("evaluation.review.title"))}
          {#if evaluationError !== null}
            <p role="alert" class="text-[var(--fs-sm)] text-danger">
              {messageFor(evaluationError, t)}
            </p>
          {:else if evaluation === null}
            <p class="text-[var(--fs-sm)] text-ink-3">{t("evaluation.unavailable")}</p>
          {:else}
            {#if evaluation.aggregate.overall !== null}
              <p class="mb-[var(--sp-3)] text-[var(--fs-sm)] text-ink-3">
                {t("evaluation.bookAverage", { rating: num(evaluation.aggregate.overall / 2) })}
              </p>
            {/if}
            <div class="grid gap-[var(--sp-3)] sm:grid-cols-2">
              <label class="flex flex-col gap-1 text-[var(--fs-sm)] text-ink-2">
                {t("evaluation.review.rating")}
                <select
                  value={reviewRating ?? ""}
                  onchange={(event) => {
                    const value = event.currentTarget.value;
                    reviewRating = value === "" ? null : Number(value);
                  }}
                  class="h-9 rounded-[var(--r-md)] border border-border-2 bg-surface-1 px-[var(--sp-3)] text-ink-1 outline-none focus:border-accent"
                >
                  <option value="">{t("evaluation.score.none")}</option>
                  {#each SCORE_VALUES as score (score)}
                    <option value={score}>{t("evaluation.score.outOfFive", { rating: num(score / 2) })}</option>
                  {/each}
                </select>
              </label>
            </div>
            <label class="mt-[var(--sp-3)] flex flex-col gap-1 text-[var(--fs-sm)] text-ink-2">
              {t("evaluation.review.body")}
              <textarea
                bind:value={reviewBody}
                rows="5"
                maxlength="20000"
                class="w-full resize-y rounded-[var(--r-md)] border border-border-2 bg-surface-1 p-[var(--sp-3)] text-[var(--fs-base)] text-ink-1 outline-none focus:border-accent"
              ></textarea>
            </label>

            <h3 class="mb-[var(--sp-2)] mt-[var(--sp-4)] text-[var(--fs-base)] font-medium text-ink-1">
              {t("evaluation.rubric.title")}
            </h3>
            {#if evaluation.criteria.length === 0}
              <p class="text-[var(--fs-sm)] text-ink-3">{t("evaluation.rubric.noCriteria")}</p>
            {:else}
              <div class="grid gap-[var(--sp-3)] sm:grid-cols-2">
                {#each evaluation.criteria as criterion (criterion.id)}
                  <div class="flex flex-col gap-1">
                    <label class="text-[var(--fs-sm)] font-medium text-ink-2" for="rubric-{criterion.id}">
                      {criterionName(criterion)}
                    </label>
                    {#if criterionDescription(criterion) !== null}
                      <p class="text-[var(--fs-xs)] text-ink-3">{criterionDescription(criterion)}</p>
                    {/if}
                    <select
                      id="rubric-{criterion.id}"
                      aria-label={criterionName(criterion)}
                      value={rubricValues[criterion.id] ?? ""}
                      onchange={(event) => {
                        rubricValues = {
                          ...rubricValues,
                          [criterion.id]: event.currentTarget.value,
                        };
                      }}
                      class="h-9 rounded-[var(--r-md)] border border-border-2 bg-surface-1 px-[var(--sp-3)] text-ink-1 outline-none focus:border-accent"
                    >
                      <option value="">{t("evaluation.score.none")}</option>
                      {#each SCORE_VALUES as score (score)}
                        <option value={score}>{t("evaluation.score.outOfFive", { rating: num(score / 2) })}</option>
                      {/each}
                    </select>
                    <input
                      value={rubricNotes[criterion.id] ?? ""}
                      aria-label={t("evaluation.rubric.note", { criterion: criterionName(criterion) })}
                      placeholder={t("evaluation.rubric.notePlaceholder")}
                      maxlength="5000"
                      oninput={(event) => {
                        rubricNotes = {
                          ...rubricNotes,
                          [criterion.id]: event.currentTarget.value,
                        };
                      }}
                      class="h-9 rounded-[var(--r-md)] border border-border-2 bg-surface-1 px-[var(--sp-3)] text-[var(--fs-sm)] text-ink-1 outline-none focus:border-accent"
                    />
                  </div>
                {/each}
              </div>
            {/if}
            <div class="mt-[var(--sp-4)]">
              <Button
                variant="primary"
                loading={evaluationSaving}
                disabled={evaluationSaving}
                onclick={() => void saveReviewAndRubric()}
              >
                {t("common.save")}
              </Button>
            </div>
          {/if}
        </Card>

        <Card>
          {@render sectionTitle(t("book.acquire"))}
          <dl class="grid grid-cols-2 gap-[var(--sp-4)] sm:grid-cols-3">
            {@render fact(t("book.acquire.date"), book.acquired_date ?? "—")}
            {@render fact(t("book.acquire.from"), book.acquired_from ?? "—")}
            {@render fact(t("book.acquire.price"), priceOf(book.price_minor, book.price_currency) ?? "—", true)}
            {@render fact(t("book.acquire.condition"), book.condition === null ? "—" : conditionLabel(book.condition))}
            {@render fact(t("book.location.room"), book.room ?? "—")}
            {@render fact(t("book.location.shelf"), book.shelf ?? "—")}
            {@render fact(t("book.location.box"), book.box_name ?? "—")}
          </dl>
        </Card>
      {:else if tab === "reading"}
        <Card>
          {@render sectionTitle(t("book.tab.reading"))}
          <dl class="grid grid-cols-2 gap-[var(--sp-4)] sm:grid-cols-3">
            {@render fact(t("wizard.field.status"), statusLabel(book.reading_status))}
            {@render fact(t("book.currentPage"), book.current_page === null ? "—" : num(book.current_page))}
            {@render fact(t("book.rating"), book.rating === null ? "—" : num(book.rating / 2))}
          </dl>
          <div class="mt-[var(--sp-4)]">
            <ProgressBar value={book.progress_pct} label={t("book.progress")} showValue />
          </div>
          <!-- The tab a reader opens while reading: this is where the page they are on
               gets written, without leaving the book or opening the edit modal. -->
          <div class="mt-[var(--sp-4)]">
            {@render pageEntry(book)}
          </div>
        </Card>
      {:else if tab === "organize"}
        <Card>
          {@render sectionTitle(t("book.organize.categories"))}
          {#if detail.categories.length === 0}
            <p class="text-[var(--fs-base)] text-ink-3">{t("book.organize.noCategories")}</p>
          {:else}
            <ul class="flex flex-wrap gap-[var(--sp-2)]">
              {#each detail.categories as cid (cid)}
                {@const cat = categoryById.get(cid)}
                <li>
                  {@render chip(cat === undefined ? cid.slice(0, 8) : categoryName(cat))}
                </li>
              {/each}
            </ul>
          {/if}
        </Card>

        <Card>
          {@render sectionTitle(t("book.organize.tags"))}
          {#if detail.tags.length === 0}
            <p class="text-[var(--fs-base)] text-ink-3">{t("book.organize.noTags")}</p>
          {:else}
            <ul class="flex flex-wrap gap-[var(--sp-2)]">
              {#each detail.tags as tid (tid)}
                <li>{@render chip(tagName(tid))}</li>
              {/each}
            </ul>
          {/if}
        </Card>
      {:else if tab === "notes"}
        <Card>
          <div class="flex flex-wrap items-center justify-between gap-[var(--sp-3)]">
            {@render sectionTitle(t("book.tab.notes"))}
            <Button variant="secondary" onclick={() => { noteTitle = ""; noteFormError = null; noteEditorOpen = true; }}>
              {#snippet iconStart()}
                <Plus class="size-4 no-mirror" strokeWidth={1.75} />
              {/snippet}
              {t("book.notes.add")}
            </Button>
          </div>

          {#if notePages.length === 0}
            <div class="mt-[var(--sp-3)]">
              <EmptyState title={t("book.notes.empty")} body={t("book.notes.body")} compact />
            </div>
          {:else}
            <ul class="mt-[var(--sp-3)] flex flex-col gap-[var(--sp-2)]">
              {#each notePages as row (row.id)}
                <li class="flex items-center gap-[var(--sp-2)] rounded-[var(--r-md)] border border-border-1 bg-surface-1 p-[var(--sp-2)]">
                  <button
                    type="button"
                    onclick={() => openNoteEditor(row)}
                    class="flex min-w-0 flex-1 items-center gap-[var(--sp-2)] text-start"
                  >
                    {#if row.is_pinned}
                      <StickyNote class="size-4 shrink-0 text-accent no-mirror" strokeWidth={1.5} aria-hidden="true" />
                    {:else}
                      <StickyNote class="size-4 shrink-0 text-ink-3 no-mirror" strokeWidth={1.5} aria-hidden="true" />
                    {/if}
                    <span class="bidi-auto min-w-0 flex-1 truncate text-[var(--fs-base)] text-ink-1" dir="auto">
                      {row.title.trim().length > 0 ? row.title : t("notes.untitled")}
                    </span>
                  </button>
                  <button
                    type="button"
                    aria-label={t("common.delete")}
                    title={t("common.delete")}
                    disabled={noteWorking}
                    onclick={() => void removeNotePage(row)}
                    class="inline-flex items-center justify-center rounded-[var(--r-md)] p-1.5 text-ink-3 transition-colors hover:text-danger disabled:opacity-50"
                  >
                    <Trash2 class="size-3.5 no-mirror" strokeWidth={1.75} />
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        </Card>
      {:else if tab === "quotes"}
        <Card>
          <div class="flex flex-wrap items-center justify-between gap-[var(--sp-3)]">
            {@render sectionTitle(t("book.tab.quotes"))}
            <Button variant="secondary" onclick={() => openQuoteEditor(null)}>
              {#snippet iconStart()}
                <QuoteIcon class="size-4 no-mirror" strokeWidth={1.75} />
              {/snippet}
              {t("book.quotes.add")}
            </Button>
          </div>

          {#if quotes.length === 0}
            <div class="mt-[var(--sp-3)]">
              <EmptyState title={t("book.quotes.empty")} body={t("book.quotes.body")} compact />
            </div>
          {:else}
            <ul class="flex flex-col gap-[var(--sp-3)]">
              {#each quotes as row (row.id)}
                <li class="rounded-[var(--r-md)] border border-border-1 bg-surface-1 p-[var(--sp-3)]">
                  <span class="flex items-start gap-[var(--sp-2)]">
                    <span class="mt-1.5 size-2.5 shrink-0 rounded-full {COLOR_CLASS[row.color]}" aria-hidden="true"></span>
                    <span class="flex min-w-0 flex-1 flex-col gap-1">
                      {#if row.text_ar}
                        <blockquote class="bidi-auto text-[var(--fs-base)] leading-relaxed text-ink-1" dir="auto">
                          {row.text_ar}
                        </blockquote>
                      {/if}
                      {#if row.text_en}
                        <blockquote class="bidi-auto text-[var(--fs-base)] leading-relaxed text-ink-1" dir="auto">
                          {row.text_en}
                        </blockquote>
                      {/if}
                      {#if row.text_ar === null && row.text_en === null}
                        <blockquote class="bidi-auto text-[var(--fs-base)] leading-relaxed text-ink-1" dir="auto">
                          {row.text}
                        </blockquote>
                      {/if}
                    </span>
                  </span>
                  <span class="mt-[var(--sp-2)] flex flex-wrap items-center gap-[var(--sp-2)] text-[var(--fs-sm)] text-ink-3">
                    {#if row.page !== null}
                      <span class="bidi-ltr tnum">{num(row.page)}</span>
                    {/if}
                    {#if row.chapter !== null}
                      <span class="bidi-auto" dir="auto">{row.chapter}</span>
                    {/if}
                    {#if row.page !== null || row.chapter !== null}
                      <span aria-hidden="true">·</span>
                    {/if}
                    <span>{dateOf(row.created_at)}</span>
                    <span class="ms-auto flex items-center gap-1">
                      <button
                        type="button"
                        aria-label={t("common.edit")}
                        title={t("common.edit")}
                        onclick={() => openQuoteEditor(row)}
                        class="inline-flex items-center justify-center rounded-[var(--r-md)] border border-border-2 bg-surface-1 p-1.5 text-ink-2 transition-colors hover:text-ink-1"
                      >
                        <Pencil class="size-3.5 no-mirror" strokeWidth={1.75} />
                      </button>
                      <button
                        type="button"
                        aria-label={t("common.delete")}
                        title={t("common.delete")}
                        disabled={quoteWorking}
                        onclick={() => void removeQuote(row)}
                        class="inline-flex items-center justify-center rounded-[var(--r-md)] border border-border-2 bg-surface-1 p-1.5 text-ink-2 transition-colors hover:border-danger/50 hover:text-danger disabled:opacity-50"
                      >
                        <Trash2 class="size-3.5 no-mirror" strokeWidth={1.75} />
                      </button>
                    </span>
                  </span>
                  {#if row.note !== null}
                    <p class="bidi-auto mt-[var(--sp-2)] border-t border-border-1 pt-[var(--sp-2)] text-[var(--fs-sm)] text-ink-2" dir="auto">
                      {row.note}
                    </p>
                  {/if}
                </li>
              {/each}
            </ul>
          {/if}
        </Card>
      {:else}
        <!-- Files (M8): the one tab with a backend behind it. The empty state is the designed
             one; the list is real, and every row's actions go through a command. -->
        <Card>
          <div class="flex flex-wrap items-center justify-between gap-[var(--sp-3)]">
            {@render sectionTitle(t("book.files.title"))}
            <Button variant="secondary" loading={picking} onclick={() => void attachPicked()}>
              {#snippet iconStart()}
                <Paperclip class="size-4 no-mirror" strokeWidth={1.75} />
              {/snippet}
              {t("book.files.add")}
            </Button>
          </div>

          {#if filesLoading}
            <ul class="mt-[var(--sp-4)] flex flex-col gap-2">
              {#each [0, 1] as i (i)}
                <li class="h-10 animate-pulse rounded-[var(--r-md)] border border-border-1 bg-surface-2"></li>
              {/each}
            </ul>
          {:else if filesFailed}
            <p class="mt-[var(--sp-4)] text-[var(--fs-base)] text-ink-3">{t("book.files.empty")}</p>
          {:else if files.length === 0}
            <div class="mt-[var(--sp-4)]">
              <EmptyState title={t("book.files.empty")} body={t("book.files.body")} compact />
            </div>
          {:else}
            <ul class="mt-[var(--sp-4)] flex flex-col gap-2">
              {#each files as row (row.id)}
                <li
                  class="flex flex-wrap items-center gap-2 rounded-[var(--r-md)] border border-border-1 bg-surface-1 px-[var(--sp-3)] py-2"
                >
                  <FileText class="size-4 shrink-0 text-ink-3 no-mirror" strokeWidth={1.75} />
                  <span class="min-w-0 flex-1 truncate text-[var(--fs-base)] text-ink-1" dir="auto">
                    {row.original_name}
                  </span>
                  <span
                    class="rounded-[var(--r-full)] border border-border-2 bg-surface-2 px-2 py-0.5 text-[var(--fs-sm)] text-ink-2"
                  >
                    {kindLabel(row.kind)}
                  </span>
                  <span
                    class="rounded-[var(--r-full)] border border-border-2 bg-surface-2 px-2 py-0.5 text-[var(--fs-sm)] text-ink-2"
                  >
                    {row.storage_mode === "copy"
                      ? t("wizard.files.mode.copy")
                      : t("wizard.files.mode.reference")}
                  </span>

                  <div class="flex items-center gap-1">
                    <button
                      type="button"
                      aria-label={t("book.files.open")}
                      title={t("book.files.open")}
                      onclick={() => void openAttachment(row)}
                      class="inline-flex items-center justify-center rounded-[var(--r-md)] border border-border-2 bg-surface-1 p-1.5 text-ink-2 transition-colors hover:text-ink-1"
                    >
                      <ExternalLink class="size-4 no-mirror" strokeWidth={1.75} />
                    </button>
                    <button
                      type="button"
                      aria-label={t("book.files.reveal")}
                      title={t("book.files.reveal")}
                      onclick={() => void revealAttachment(row)}
                      class="inline-flex items-center justify-center rounded-[var(--r-md)] border border-border-2 bg-surface-1 p-1.5 text-ink-2 transition-colors hover:text-ink-1"
                    >
                      <FolderOpen class="size-4 no-mirror" strokeWidth={1.75} />
                    </button>
                    <button
                      type="button"
                      aria-label={t("common.delete")}
                      title={t("common.delete")}
                      disabled={deleting}
                      onclick={() => void removeFile(row)}
                      class="inline-flex items-center justify-center rounded-[var(--r-md)] border border-border-2 bg-surface-1 p-1.5 text-ink-2 transition-colors hover:border-danger/50 hover:text-danger disabled:opacity-50"
                    >
                      <Trash2 class="size-4 no-mirror" strokeWidth={1.75} />
                    </button>
                  </div>
                </li>
              {/each}
            </ul>
          {/if}

          <div class="mt-[var(--sp-5)]">
            <Field
              label={t("wizard.files.storageMode")}
              for="book-file-mode"
              hint={t("wizard.files.mode.hint")}
            >
              <select
                id="book-file-mode"
                value={fileMode}
                onchange={(e) => (fileMode = e.currentTarget.value as StorageMode)}
                class="h-9 w-full rounded-[var(--r-md)] border border-border-2 bg-surface-1 px-[var(--sp-3)] text-[var(--fs-base)] outline-none focus:border-accent"
              >
                <option value="copy">{t("wizard.files.mode.copy")}</option>
                <option value="reference">{t("wizard.files.mode.reference")}</option>
              </select>
            </Field>
          </div>
        </Card>
      {/if}
    </div>
  {/if}
</div>

{#if detail !== null}
  <BookEdit
    open={editOpen}
    {detail}
    {authors}
    {publishers}
    {seriesList}
    {categories}
    {tags}
    onclose={() => (editOpen = false)}
    onsaved={() => void load()}
  />
{/if}

<!-- Quote add/edit lives on the page, not in the tab: an editor that closes when the
     *tab* switches would eat the user's work. `bookId` anchors a new quote to this book. -->
<QuoteEdit
  open={quoteEditorOpen}
  bookId={id}
  bookTitle={detail?.book.title ?? null}
  quote={quotesEditing}
  onclose={() => (quoteEditorOpen = false)}
  onsaved={() => {
    toast.success(t("toast.quoteSaved"));
    void reloadQuotes();
  }}
/>

<!-- Add-note modal: one field, because a page's identity is its title — the rest is the
     editor's job the moment the page exists. -->
<Modal open={noteEditorOpen} onclose={() => (noteSaving ? undefined : (noteEditorOpen = false))} labelledBy="book-note-form-title">
  <h2 id="book-note-form-title" class="border-b border-border-1 px-6 py-4 text-[var(--fs-lg)] font-semibold text-ink-1">
    {t("book.notes.add")}
  </h2>

  <form class="flex flex-col gap-[var(--sp-4)] overflow-y-auto px-6 py-5" onsubmit={(e) => { e.preventDefault(); void addNotePage(); }}>
    <Field label={t("notes.title")} for="book-note-title" hint={t("notes.title.hint")}>
      <input
        id="book-note-title"
        bind:value={noteTitle}
        maxlength={300}
        class="bidi-auto h-9 w-full rounded-[var(--r-md)] border border-border-2 bg-surface-1 px-[var(--sp-3)] text-[var(--fs-base)] text-ink-1 outline-none focus:border-accent"
      />
    </Field>

    {#if noteFormError !== null}
      <p role="alert" class="bidi-auto rounded-[var(--r-md)] bg-danger-soft px-[var(--sp-3)] py-[var(--sp-2)] text-[var(--fs-sm)] text-danger" dir="auto">
        {noteFormError}
      </p>
    {/if}

    <div class="flex items-center justify-end gap-[var(--sp-2)] border-t border-border-1 pt-[var(--sp-4)]">
      <Button variant="ghost" disabled={noteSaving} onclick={() => (noteEditorOpen = false)}>{t("common.cancel")}</Button>
      <Button type="submit" variant="primary" loading={noteSaving}>{t("notes.form.create")}</Button>
    </div>
  </form>
</Modal>
