import { useEffect, useRef, useState, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { FileLock2, ArchiveRestore, ShieldCheck } from "lucide-react";
import { Button } from "./components/ui/button";
import { PasswordInput } from "./components/ui/password";
import type { Preview } from "./Import";

export function Backup({
  home,
  onBusy,
}: {
  home: () => void;
  onBusy: (busy: boolean) => void;
}) {
  const [restore, setRestore] = useState(false);
  const [busy, setBusy] = useState(false);
  const [preview, setPreview] = useState<Preview>();
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");
  const password = useRef<HTMLInputElement>(null);
  const confirm = useRef<HTMLInputElement>(null);
  const count = preview?.rows.filter((a) => !a.duplicate).length ?? 0;

  useEffect(() => {
    onBusy(busy);
    return () => onBusy(false);
  }, [busy, onBusy]);

  useEffect(
    () => () => {
      void invoke("cancel").catch(() => {});
    },
    [],
  );

  function switchMode(value: boolean) {
    setRestore(value);
    setError("");
    setMessage("");
  }
  async function submit(event: FormEvent) {
    event.preventDefault();
    if (busy) return;
    setError("");
    setMessage("");
    const value = password.current?.value ?? "";
    if (
      Array.from(value).length < 12 ||
      new TextEncoder().encode(value).length > 1024
    ) {
      setError("Use at least 12 characters and at most 1,024 bytes.");
      return;
    }
    if (!restore && value !== confirm.current?.value) {
      setError("Passwords do not match.");
      return;
    }
    setBusy(true);
    if (password.current) password.current.value = "";
    if (confirm.current) confirm.current.value = "";
    try {
      if (restore) {
        const result = await invoke<Preview | null>("restore_backup", {
          password: value,
        });
        if (result) setPreview(result);
      } else {
        const saved = await invoke<number | null>("export_backup", {
          password: value,
        });
        if (saved !== null)
          setMessage(
            "Encrypted backup saved · " +
              saved +
              (saved === 1 ? " account" : " accounts"),
          );
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function finish(save: boolean) {
    if (!preview || busy) return;
    setBusy(true);
    setError("");
    try {
      if (save) {
        const added = await invoke<number>("confirm", { token: preview.token });
        setMessage(
          "Restored " + added + (added === 1 ? " account." : " accounts."),
        );
      } else await invoke("cancel");
      setPreview(undefined);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="flow backup">
      <h1>{preview ? "Restore preview" : "Backup & restore"}</h1>
      {!preview && (
        <div className="tabs">
          <Button
            disabled={busy}
            aria-pressed={!restore}
            onClick={() => switchMode(false)}
          >
            <FileLock2 />
            Backup
          </Button>
          <Button
            disabled={busy}
            aria-pressed={restore}
            onClick={() => switchMode(true)}
          >
            <ArchiveRestore />
            Restore
          </Button>
        </div>
      )}
      {message && (
        <div className="review flow" role="status">
          <ShieldCheck />
          <strong>{message}</strong>
          <small>
            {restore
              ? "Check the codes before removing any other authenticator."
              : "Keep the password somewhere safe and separate from the file."}
          </small>
          <Button className="surface" onClick={home}>
            Back to accounts
          </Button>
        </div>
      )}
      {preview ? (
        <>
          <strong>
            {count} new · {preview.rows.length - count} duplicates
          </strong>
          <p>
            Existing accounts will stay unchanged. Matching keys are skipped.
          </p>
          {preview.rows.some((a) => a.counter !== null) && (
            <p className="urgent">
              An older HOTP counter may need to be synchronized with the
              service.
            </p>
          )}
          {preview.rows.map((a, i) => (
            <div className="review" key={i}>
              <b>
                {a.issuer || "Account"} · {a.name}
              </b>
              <small>
                {a.counter === null
                  ? "TOTP · " + a.period + "s"
                  : "HOTP · " + a.counter}{" "}
                · {a.algorithm} · {a.digits} digits
              </small>
              {a.duplicate && (
                <small className="urgent">Duplicate key · skipped</small>
              )}
            </div>
          ))}
          <Button
            className="primary"
            disabled={busy || count === 0}
            onClick={() => finish(true)}
          >
            Restore {count} {count === 1 ? "account" : "accounts"}
          </Button>
          <Button disabled={busy} onClick={() => finish(false)}>
            Cancel restore
          </Button>
        </>
      ) : (
        <form
          className="flow"
          autoComplete="off"
          key={String(restore)}
          onSubmit={submit}
        >
          <p>
            {restore
              ? "Enter the password you used to create the .banuaauth file. You can review the accounts before saving."
              : "Save all personal accounts, including HOTP counters, favorites and categories, to an encrypted .banuaauth file."}
          </p>
          <label>
            Backup password
            <PasswordInput
              ref={password}
              disabled={busy}
              required
              maxLength={1024}
              placeholder={
                restore ? "Password for this file" : "12 or more characters"
              }
              autoComplete="new-password"
            />
          </label>
          {!restore && (
            <label>
              Confirm backup password
              <PasswordInput
                ref={confirm}
                disabled={busy}
                required
                maxLength={1024}
                autoComplete="new-password"
              />
            </label>
          )}
          <small>
            {restore
              ? "The original Windows profile and vault password are not required."
              : "Use a unique password. It cannot be reset. Choose a new filename for every backup."}
          </small>
          <Button type="submit" className="primary" disabled={busy}>
            {busy
              ? "Processing locally…"
              : restore
                ? "Choose backup and preview"
                : "Choose where to save"}
          </Button>
        </form>
      )}
      {error && (
        <p role="alert" className="urgent">
          {error}
        </p>
      )}
    </div>
  );
}
