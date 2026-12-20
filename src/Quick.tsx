import { useEffect, useState, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Search, Star, X } from "lucide-react";
import { Button } from "./components/ui/button";
import type { Info } from "./Accounts";

type Result = Info & { id: string; code: string; remaining: number };
export function dismiss() {
  void invoke("dismiss_quick").catch(() => window.close());
}
export function Quick() {
  const [rows, setRows] = useState<Result[]>();
  const [query, setQuery] = useState("");
  const [index, setIndex] = useState(0);
  const [error, setError] = useState("");
  const busy = useRef(false);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    let active = true,
      timer: number;
    async function tick() {
      try {
        const next = await invoke<Result[]>("list");
        if (active)
          setRows(next.sort((a, b) => Number(b.favorite) - Number(a.favorite)));
      } catch {
        if (active) {
          setRows([]);
          setError("Unable to read accounts.");
        }
      }
      if (active) timer = window.setTimeout(tick, 1020 - (Date.now() % 1000));
    }
    void tick();
    const focus = () => input.current?.focus();
    focus();
    window.addEventListener("focus", focus);
    return () => {
      active = false;
      clearTimeout(timer);
      window.removeEventListener("focus", focus);
    };
  }, []);
  const hits =
    rows?.filter((a) =>
      [a.issuer, a.name, a.category].some((t) =>
        t.toLowerCase().includes(query.trim().toLowerCase()),
      ),
    ) ?? [];
  const current = Math.min(index, Math.max(0, hits.length - 1));
  const selected = hits[current]?.id;
  useEffect(() => {
    document
      .getElementById("item-" + selected)
      ?.scrollIntoView({ block: "nearest" });
  }, [selected]);
  async function copy(id: string) {
    if (busy.current) return;
    busy.current = true;
    try {
      await invoke("copy_code", { id });
      dismiss();
    } catch {
      setError("Copy failed. Try again.");
      busy.current = false;
    }
  }
  return (
    <main
      className="quick"
      data-theme="System"
      onKeyDown={(e) => {
        if (e.key === "ArrowDown" || e.key === "ArrowUp") {
          e.preventDefault();
          if (hits.length)
            setIndex(
              (current + hits.length + (e.key === "ArrowDown" ? 1 : -1)) %
                hits.length,
            );
        }
        if (
          e.key === "Enter" &&
          selected &&
          e.target === input.current &&
          !e.nativeEvent.isComposing
        ) {
          e.preventDefault();
          void copy(selected);
        }
      }}
    >
      <div className="quickSearch">
        <Search />
        <input
          ref={input}
          autoFocus
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            setIndex(0);
            setError("");
          }}
          placeholder="Find an account"
          aria-label="Find an account"
          role="combobox"
          aria-controls="results"
          aria-expanded="true"
          aria-activedescendant={selected ? "item-" + selected : undefined}
        />
        <Button size="icon" aria-label="Close" onClick={dismiss}>
          <X />
        </Button>
      </div>
      <div id="results" role="listbox" aria-label="Accounts">
        {hits.map((a, i) => (
          <button
            key={a.id}
            id={"item-" + a.id}
            role="option"
            aria-selected={current === i}
            tabIndex={-1}
            onClick={() => copy(a.id)}
          >
            <div className="min-w-0 flex-1">
              <strong className="block truncate">{a.issuer || a.name}</strong>
              <small className="block truncate">
                {[a.issuer ? a.name : "", a.category]
                  .filter(Boolean)
                  .join(" · ") || a.algorithm}
              </small>
            </div>
            {a.favorite && <Star className="shrink-0" fill="currentColor" />}
            <div className="text-right">
              <code>
                {a.code.slice(0, a.digits / 2)} {a.code.slice(a.digits / 2)}
              </code>
              <small>
                {a.counter === null ? a.remaining + "s" : "HOTP · " + a.counter}
              </small>
            </div>
          </button>
        ))}
        {!rows ? (
          <p>Opening vault…</p>
        ) : !hits.length ? (
          <p>
            {rows.length
              ? "No matching accounts."
              : "Add an account in the main window first."}
          </p>
        ) : null}
      </div>
      {error && (
        <p className="urgent" role="alert">
          {error}
        </p>
      )}
      <footer>
        ↑ ↓ Select <span>Enter to copy</span> Esc to close
      </footer>
    </main>
  );
}
