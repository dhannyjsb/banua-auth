import { invoke } from "@tauri-apps/api/core";
import {
  useEffect,
  useRef,
  useState,
  type FormEvent,
  type ReactNode,
} from "react";
import { LockKeyhole, ShieldCheck } from "lucide-react";
import { Button } from "./components/ui/button";
import { PasswordInput } from "./components/ui/password";

type Mode = "setup" | "password" | "windows";
type Status = [boolean, number];

export function VaultGate({
  children,
  quick,
}: {
  quick: boolean;
  children: (lock: () => void) => ReactNode;
}) {
  const [state, setState] = useState<Status>();
  const [failed, setFailed] = useState(false);
  const request = useRef(0);
  async function refresh() {
    const id = ++request.current;
    try {
      const next = await invoke<Status>("status");
      if (id === request.current) {
        setFailed(false);
        setState((old) =>
          old?.[0] === next[0] && old[1] === next[1] ? old : next,
        );
      }
    } catch {
      if (id === request.current) {
        setState(undefined);
        setFailed(true);
      }
    }
  }
  async function lock() {
    request.current++;
    setState(undefined);
    try {
      await invoke("lock");
      await refresh();
    } catch {
      setFailed(true);
    }
  }
  useEffect(() => {
    void refresh();
    const timer = setInterval(refresh, 500);
    function visibility() {
      if (document.hidden) {
        if (!quick) void lock();
      } else void refresh();
    }
    document.addEventListener("visibilitychange", visibility);
    return () => {
      clearInterval(timer);
      document.removeEventListener("visibilitychange", visibility);
    };
  }, []);
  useEffect(() => {
    if (!state?.[0]) return;
    let last = -Infinity;
    function touch(e: Event) {
      if (!e.isTrusted || performance.now() - last < 1000) return;
      last = performance.now();
      void invoke("activity").catch(lock);
    }
    const events = ["pointerdown", "keydown", "wheel", "pointermove"];
    events.forEach((name) => window.addEventListener(name, touch));
    return () =>
      events.forEach((name) => window.removeEventListener(name, touch));
  }, [state]);
  if (state?.[0]) return children(lock);
  return (
    <main data-theme="System">
      <header className="flex items-center gap-2.5">
        <img width="32" src="/banua.svg" alt="" />
        <strong>Banua Authenticator</strong>
      </header>
      <section className="grid place-items-center">
        {state ? (
          <Unlock key={state[1]} generation={state[1]} refresh={refresh} />
        ) : (
          <p role="status">
            {failed
              ? "Vault unavailable. Restart the desktop app."
              : "Checking vault…"}
          </p>
        )}
      </section>
      <footer className="flex items-center justify-center gap-2">
        <ShieldCheck /> Local vault · Windows DPAPI
      </footer>
    </main>
  );
}

function Unlock({
  generation,
  refresh,
}: {
  generation: number;
  refresh: () => Promise<void>;
}) {
  const [mode, setMode] = useState<Mode>();
  const [protect, setProtect] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const first = useRef<HTMLInputElement>(null);
  const second = useRef<HTMLInputElement>(null);
  const setup = mode === "setup";
  const password = mode === "password" || (setup && protect);
  useEffect(() => {
    invoke<Mode>("mode")
      .then(setMode)
      .catch(() =>
        setError("Vault unavailable. Check your Windows profile and database."),
      );
  }, []);
  async function submit(e: FormEvent) {
    e.preventDefault();
    if (busy || !mode) return;
    const value = first.current?.value ?? null;
    if (
      password &&
      (!value ||
        Array.from(value).length < 12 ||
        new TextEncoder().encode(value).length > 1024)
    ) {
      setError("Use at least 12 characters and at most 1,024 bytes.");
      return;
    }
    if (setup && password && value !== second.current?.value) {
      setError("Passwords do not match.");
      return;
    }
    setBusy(true);
    setError("");
    if (first.current) first.current.value = "";
    if (second.current) second.current.value = "";
    try {
      await invoke("unlock", { setup, password: value, generation });
      await refresh();
    } catch {
      setError(
        setup
          ? "Could not create vault. Restart to check its status."
          : "Could not unlock. Check your password and Windows account.",
      );
    } finally {
      setBusy(false);
    }
  }
  if (!mode) return <p role="status">{error || "Checking protection…"}</p>;
  return (
    <form className="vault" autoComplete="off" onSubmit={submit}>
      <span className="mark">
        <LockKeyhole />
      </span>
      <h1>{setup ? "Create your vault" : "Vault locked"}</h1>
      <p>
        {setup
          ? "Your accounts are encrypted on this PC. Create a backup in Settings. You can also restore a backup after setup."
          : password
            ? "Enter your master password to unlock this vault."
            : "Use your signed-in Windows account to unlock."}
      </p>
      {setup && (
        <label className="choice">
          <input
            type="checkbox"
            checked={protect}
            disabled={busy}
            onChange={(e) => {
              setProtect(e.target.checked);
              setError("");
            }}
          />
          Use a master password
        </label>
      )}
      {password && (
        <>
          <label className="field">
            Master password
            <PasswordInput
              ref={first}
              autoFocus
              autoComplete="new-password"
              placeholder={setup ? "12 or more characters" : undefined}
              disabled={busy}
              required
              maxLength={1024}
            />
          </label>
          {setup && (
            <label className="field">
              Confirm password
              <PasswordInput
                ref={second}
                autoComplete="new-password"
                disabled={busy}
                required
                maxLength={1024}
              />
            </label>
          )}
        </>
      )}
      {setup && (
        <p>
          {protect
            ? "Keep this password safe. It can’t be changed or recovered in this version."
            : "Anyone using your unlocked Windows session can open this vault. Protection can’t be changed in this version."}
        </p>
      )}
      {error && (
        <p className="urgent" role="alert">
          {error}
        </p>
      )}
      <Button className="primary" type="submit" disabled={busy}>
        {busy ? "Please wait…" : setup ? "Create vault" : "Unlock vault"}
      </Button>
      <small>Locks on minimize, Windows lock or 5 minutes of inactivity.</small>
    </form>
  );
}
