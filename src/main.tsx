import { useEffect, useState, useRef } from "react";
import { Quick, dismiss } from "./Quick";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { DesktopSettings, type Desktop } from "./DesktopSettings";
import { Backup } from "./Backup";
import { Archive } from "lucide-react";
import { Accounts } from "./Accounts";
import { VaultGate } from "./VaultGate";
import { LockKeyhole } from "lucide-react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import {
  Box,
  Layers,
  Hexagon,
  Search,
  SlidersHorizontal,
  X,
  Eye,
  EyeOff,
  Monitor,
  Sun,
  Moon,
  FlaskConical,
  ChevronLeft,
  WifiOff,
} from "lucide-react";
import { Button } from "./components/ui/button";
import "./style.css";

type Example = {
  algorithm: string;
  code: string;
  remaining: number;
  period: number;
};
const icons = [Hexagon, Layers, Box];
const themes = ["System", "Light", "Dark"];
function Countdown({ item }: { item: Example }) {
  return (
    <div
      className={"timer " + (item.remaining <= 5 ? "urgent" : "")}
      aria-label={item.remaining + " seconds remaining"}
    >
      <svg viewBox="0 0 40 40" aria-hidden="true">
        <circle cx="20" cy="20" r="17" opacity=".15" />
        <circle
          cx="20"
          cy="20"
          r="17"
          pathLength="100"
          strokeDasharray={(item.remaining / item.period) * 100 + " 100"}
        />
      </svg>
      {item.remaining}
    </div>
  );
}
function App({ lock }: { lock: () => void }) {
  const [demo, setDemo] = useState(false);
  const [desktop, setDesktop] = useState<Desktop>();
  useEffect(() => {
    void invoke<Desktop>("desktop_settings")
      .then(setDesktop)
      .catch(() => setDesktop(undefined));
  }, []);
  const [theme, setTheme] = useState(0);
  const [backup, setBackup] = useState(false);
  const [backupBusy, setBackupBusy] = useState(false);
  const [settings, setSettings] = useState(false);
  const [digits, setDigits] = useState(6);
  const [period, setPeriod] = useState(30);
  const [query, setQuery] = useState("");
  const [hidden, setHidden] = useState(false);
  const [items, setItems] = useState<Example[] | null>(null);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (!demo || settings) return;
    let active = true,
      timer: number;
    async function tick() {
      try {
        const next = await invoke<Example[]>("examples", { digits, period });
        if (active) setItems(next);
      } catch {
        if (active) setItems([]);
      }
      if (active) timer = window.setTimeout(tick, 1010 - (Date.now() % 1000));
    }
    setItems(null);
    void tick();
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [digits, period, demo, settings]);
  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (!demo && !settings) return;
      if (e.key === "Escape") {
        if (backupBusy) return;
        if (backup) {
          setBackup(false);
          return;
        }
        setSettings(false);
        setQuery("");
      }
      if (e.ctrlKey && e.key === "f") {
        e.preventDefault();
        input.current?.select();
      }
    }
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [demo, settings, backup, backupBusy]);
  const action = hidden ? "Show codes" : "Hide codes";
  const visible = items?.filter((item) =>
    item.algorithm
      .toLowerCase()
      .replace("-", "")
      .includes(query.trim().toLowerCase().replace("-", "")),
  );
  return (
    <main data-theme={themes[theme]}>
      <header className="flex items-center gap-2.5">
        <img width="32" src="/banua.svg" alt="" />
        <strong>Banua Authenticator</strong>
        <Button
          className="ml-auto"
          size="icon"
          title="Lock vault"
          aria-label="Lock vault"
          onClick={lock}
        >
          <LockKeyhole />
        </Button>
        <Button
          size="icon"
          title={
            backup
              ? "Back to settings"
              : settings
                ? "Back to codes"
                : "Settings"
          }
          aria-label={
            backup
              ? "Back to settings"
              : settings
                ? "Back to codes"
                : "Settings"
          }
          disabled={backupBusy}
          onClick={() => (backup ? setBackup(false) : setSettings(!settings))}
        >
          {settings ? <ChevronLeft /> : <SlidersHorizontal />}
        </Button>
      </header>
      <section>
        {backup ? (
          <Backup
            onBusy={setBackupBusy}
            home={() => {
              setBackup(false);
              setSettings(false);
              setDemo(false);
            }}
          />
        ) : settings ? (
          <>
            <h1>Settings</h1>
            <Button
              className="surface w-full mt-4"
              onClick={() => setBackup(true)}
            >
              <Archive />
              Backup &amp; restore
            </Button>
            <div className="settings">
              <label>
                Appearance
                <select
                  value={theme}
                  onChange={(e) => setTheme(+e.target.value)}
                >
                  {themes.map((name, i) => (
                    <option key={name} value={i}>
                      {name}
                    </option>
                  ))}
                </select>
              </label>
              <label>
                Show RFC examples
                <input
                  type="checkbox"
                  role="switch"
                  checked={demo}
                  onChange={(e) => setDemo(e.target.checked)}
                />
              </label>
              {demo && (
                <>
                  <label>
                    Demo code length
                    <select
                      value={digits}
                      onChange={(e) => setDigits(+e.target.value)}
                    >
                      {[6, 8].map((n) => (
                        <option key={n} value={n}>
                          {n} digits
                        </option>
                      ))}
                    </select>
                  </label>
                  <label>
                    Demo interval
                    <select
                      value={period}
                      onChange={(e) => setPeriod(+e.target.value)}
                    >
                      {[15, 30, 45, 60].map((n) => (
                        <option key={n} value={n}>
                          {n} seconds
                        </option>
                      ))}
                    </select>
                  </label>
                </>
              )}
            </div>
            <p>Appearance and example options reset on lock.</p>
            {desktop ? (
              <DesktopSettings prefs={desktop} update={setDesktop} />
            ) : (
              <p role="alert">Windows settings unavailable</p>
            )}
            <Button onClick={() => setSettings(false)}>
              <ChevronLeft /> Back to codes
            </Button>
          </>
        ) : !demo ? (
          <Accounts timeout={desktop?.timeout ?? 15} />
        ) : (
          <>
            <div className="flex items-center gap-2">
              <h1>Test codes</h1>
              <Button
                size="icon"
                className="ml-auto"
                title={action}
                aria-label={action}
                onClick={() => setHidden(!hidden)}
              >
                {hidden ? <EyeOff /> : <Eye />}
              </Button>
            </div>
            <div className="search flex items-center gap-2">
              <Search />
              <input
                ref={input}
                className="min-w-0 flex-1"
                type="text"
                placeholder="Search algorithms"
                aria-label="Search algorithms"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
              />
              {query ? (
                <Button
                  size="icon"
                  aria-label="Clear search"
                  onClick={() => {
                    setQuery("");
                    input.current?.focus();
                  }}
                >
                  <X />
                </Button>
              ) : (
                <kbd>Ctrl F</kbd>
              )}
            </div>
            <div className="grid gap-3">
              {visible?.map((item) => {
                const index = items!.indexOf(item);
                const Icon = icons[index];
                const half = item.code.length / 2;
                return (
                  <article key={item.algorithm}>
                    <span className={"mark m" + index}>
                      <Icon />
                    </span>
                    <div>
                      <h2>{item.algorithm}</h2>
                      <code>
                        {hidden
                          ? "•".repeat(half) + " " + "•".repeat(half)
                          : item.code.slice(0, half) +
                            " " +
                            item.code.slice(half)}
                      </code>
                    </div>
                    <Countdown item={item} />
                  </article>
                );
              })}
              {!items ? (
                <p>Loading codes…</p>
              ) : !items.length ? (
                <p role="alert">
                  Codes unavailable. Open the desktop app and check your Windows
                  clock.
                </p>
              ) : !visible?.length ? (
                <p>No matching algorithms.</p>
              ) : null}
            </div>
            <p className="flex gap-2">
              <FlaskConical className="shrink-0" />
              Public RFC 6238 examples. These codes can’t protect real accounts.
            </p>
          </>
        )}
      </section>
      <footer className="flex items-center gap-2">
        <WifiOff />
        Offline
        <span className="ml-auto">
          {demo
            ? "Demo / " + period + "s"
            : desktop?.registered
              ? desktop.shortcut
              : "Check shortcut settings"}
        </span>
        {theme === 0 ? <Monitor /> : theme === 1 ? <Sun /> : <Moon />}
      </footer>
    </main>
  );
}
const quick = getCurrentWindow().label === "quick";
if (quick) {
  document.body.classList.add("popup");
  document.title = "Quick Authenticator";
  window.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      e.preventDefault();
      dismiss();
    }
  });
}
createRoot(document.getElementById("root")!).render(
  <VaultGate quick={quick}>
    {(lock) => (quick ? <Quick /> : <App lock={lock} />)}
  </VaultGate>,
);
