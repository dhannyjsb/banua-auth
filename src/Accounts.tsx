import { useState, useEffect, useRef, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Plus,
  Search,
  Star,
  ChevronLeft,
  ArrowUp,
  ArrowDown,
  Trash2,
  Copy,
  PenLine,
  StepForward,
  ShieldPlus,
  Eye,
  EyeOff,
} from "lucide-react";
import { Button } from "./components/ui/button";
import { Import } from "./Import";
export type Info = {
  name: string;
  issuer: string;
  category: string;
  icon: string;
  favorite: boolean;
  algorithm: string;
  digits: number;
  counter: string | null;
  period: number;
};
type Card = Info & { id: string; remaining: number; code: string };

const UNAVAILABLE = "Accounts unavailable. Lock and reopen the vault.";

export function Accounts({ timeout }: { timeout: number }) {
  const [items, setItems] = useState<Card[]>();
  const [adding, setAdding] = useState(false);
  const [editing, setEditing] = useState<Card>();
  const [remove, setRemove] = useState(false);
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState("");
  const [hidden, setHidden] = useState(false);
  const [notice, setNotice] = useState("");
  const [error, setError] = useState("");
  const [revision, setRevision] = useState(0);
  const search = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (adding || editing) return;
    let active = true,
      timer: number;
    async function update() {
      try {
        const data = await invoke<Card[]>("list");
        if (active) {
          setItems(data);
          setError((old) => (old === UNAVAILABLE ? "" : old));
        }
      } catch {
        if (active) {
          setItems(undefined);
          setError(UNAVAILABLE);
        }
      }
      if (active) timer = window.setTimeout(update, 1020 - (Date.now() % 1000));
    }
    void update();
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [revision, adding, editing]);
  useEffect(() => {
    if (!notice) return;
    const timer = setTimeout(() => setNotice(""), 2500);
    return () => clearTimeout(timer);
  }, [notice]);
  function home() {
    setAdding(false);
    setEditing(undefined);
    setRemove(false);
    setError("");
  }
  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (e.ctrlKey && e.key === "f") {
        e.preventDefault();
        search.current?.select();
      }
      if (e.key === "Escape") {
        home();
        setQuery("");
      }
    }
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);
  async function change(
    id: string,
    action: string,
    data: Record<string, string> = {},
  ) {
    try {
      await invoke("change", { id, operation: { action, ...data } });
      // Reordering keeps the editor open so an account can move several places.
      if (action === "up" || action === "down") {
        setError("");
        setNotice("Moved " + action);
        return;
      }
      home();
      setRevision((r) => r + 1);
      if (action === "delete" || action === "edit") setFilter("");
    } catch (e) {
      setError(String(e));
    }
  }
  async function copy(id: string) {
    try {
      await invoke("copy_code", { id });
      setNotice("Copied · clears in " + timeout + "s");
      setError("");
    } catch (e) {
      setError(String(e));
    }
  }
  function save(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const data = new FormData(e.currentTarget);
    if (editing)
      void change(
        editing.id,
        "edit",
        Object.fromEntries(data) as Record<string, string>,
      );
  }
  if (adding)
    return (
      <Import
        back={(count) => {
          home();
          if (count >= 0) {
            setFilter("");
            setQuery("");
            setNotice("Imported " + count);
          }
        }}
      />
    );
  if (editing)
    return (
      <form className="flow" onSubmit={save}>
        <div className="flex items-center gap-2">
          <Button size="icon" type="button" title="Back" onClick={home}>
            <ChevronLeft />
          </Button>
          <h1>Edit account</h1>
        </div>
        <small>
          {editing.algorithm} · {editing.digits} digits ·{" "}
          {editing.counter === null
            ? editing.period + "s"
            : "Counter " + editing.counter}
        </small>
        {(["issuer", "name", "category", "icon"] as const).map((field) => (
          <label key={field}>
            {field === "icon"
              ? "Custom icon (emoji or initials)"
              : field[0].toUpperCase() + field.slice(1)}
            <input
              name={field}
              defaultValue={editing[field]}
              maxLength={field === "icon" ? 4 : 80}
              required={field === "name"}
            />
          </label>
        ))}
        {notice && (
          <div className="notice" role="status">
            {notice}
          </div>
        )}
        <Button className="primary" type="submit">
          Save changes
        </Button>
        <div className="flex gap-2">
          <Button
            className="surface flex-1"
            type="button"
            onClick={() => change(editing.id, "up")}
          >
            <ArrowUp />
            Move up
          </Button>
          <Button
            className="surface flex-1"
            type="button"
            onClick={() => change(editing.id, "down")}
          >
            <ArrowDown />
            Move down
          </Button>
        </div>
        {remove ? (
          <>
            <p>
              Deleting this key can lock you out. Make sure you have another way
              to sign in.
            </p>
            <Button
              type="button"
              className="urgent surface"
              onClick={() => change(editing.id, "delete")}
            >
              Permanently delete account
            </Button>
          </>
        ) : (
          <Button
            type="button"
            className="urgent"
            onClick={() => setRemove(true)}
          >
            <Trash2 />
            Delete account
          </Button>
        )}
        {error && (
          <p role="alert" className="urgent">
            {error}
          </p>
        )}
      </form>
    );
  const visible = items?.filter(
    (a) =>
      (filter === "*"
        ? a.favorite
        : !filter || "cat:" + a.category === filter) &&
      [a.issuer, a.name, a.category].some((t) =>
        t.toLowerCase().includes(query.trim().toLowerCase()),
      ),
  );
  return (
    <>
      <div className="flex gap-2 items-center">
        <h1>Accounts</h1>
        <Button
          size="icon"
          className="ml-auto"
          title={hidden ? "Show codes" : "Hide codes"}
          onClick={() => setHidden(!hidden)}
        >
          {hidden ? <EyeOff /> : <Eye />}
        </Button>
        <Button className="primary" onClick={() => setAdding(true)}>
          <Plus />
          Add
        </Button>
      </div>
      {!!items?.length && (
        <div className="search flex gap-2 items-center">
          <Search />
          <input
            className="min-w-0 flex-1"
            ref={search}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            aria-label="Search accounts"
            placeholder="Search accounts"
          />
          <select
            aria-label="Filter"
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            className="max-w-32"
          >
            <option value="">All</option>
            <option value="*">Favorites</option>
            {Array.from(
              new Set(items.map((a) => a.category).filter(Boolean)),
            ).map((c) => (
              <option key={c} value={"cat:" + c}>
                {c}
              </option>
            ))}
          </select>
        </div>
      )}
      {notice && (
        <div className="notice" role="status">
          {notice}
        </div>
      )}
      {error && (
        <p className="urgent" role="alert">
          {error}
        </p>
      )}
      {!items && !error ? (
        <p>Opening accounts…</p>
      ) : items?.length === 0 ? (
        <div className="empty">
          <ShieldPlus />
          <h2>Add your first account</h2>
          <p>
            Scan a Google Authenticator export, choose a QR image or enter a
            setup key.
          </p>
          <Button className="primary" onClick={() => setAdding(true)}>
            Import or enter key
          </Button>
          <small>
            Keep your original authenticator until you verify the codes.
          </small>
        </div>
      ) : !visible?.length && !error ? (
        <p>No matching accounts.</p>
      ) : null}
      <div className="grid gap-3">
        {visible?.map((a) => (
          <article className="account" key={a.id}>
            <div className="flex gap-2 items-center">
              <span className="mark">
                {a.icon || Array.from(a.issuer || a.name)[0].toUpperCase()}
              </span>
              <div className="min-w-0 flex-1">
                <strong className="block truncate">{a.issuer || a.name}</strong>
                <small className="block truncate">
                  {[a.issuer ? a.name : "", a.category]
                    .filter(Boolean)
                    .join(" · ") || a.algorithm}
                </small>
              </div>
              <Button
                size="icon"
                title="Favorite"
                aria-pressed={a.favorite}
                onClick={() => change(a.id, "favorite")}
              >
                <Star fill={a.favorite ? "currentColor" : "none"} />
              </Button>
              <Button
                size="icon"
                title="Edit account"
                onClick={() => {
                  setError("");
                  setEditing(a);
                }}
              >
                <PenLine />
              </Button>
            </div>
            <div className="flex items-center gap-1">
              <button
                className="codecopy"
                title="Copy code"
                onClick={() => copy(a.id)}
              >
                <code>
                  {hidden
                    ? "•".repeat(a.digits)
                    : a.code.slice(0, a.digits / 2) +
                      " " +
                      a.code.slice(a.digits / 2)}
                </code>
                <Copy />
              </button>
              {a.counter === null ? (
                <div className={"timer " + (a.remaining <= 5 ? "urgent" : "")}>
                  <svg viewBox="0 0 40 40">
                    <circle cx="20" cy="20" r="17" opacity=".15" />
                    <circle
                      cx="20"
                      cy="20"
                      r="17"
                      pathLength="100"
                      strokeDasharray={(100 * a.remaining) / a.period + " 100"}
                    />
                  </svg>
                  {a.remaining}
                </div>
              ) : (
                <Button
                  className="ml-auto"
                  title="Advance HOTP counter"
                  onClick={() =>
                    change(a.id, "advance", { counter: a.counter! })
                  }
                >
                  <StepForward />
                  Next
                </Button>
              )}
            </div>
            {a.counter !== null && (
              <small>HOTP · counter {a.counter} · advance after use</small>
            )}
          </article>
        ))}
      </div>
    </>
  );
}
