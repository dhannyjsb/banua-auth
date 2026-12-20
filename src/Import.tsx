import { useEffect, useRef, useState, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Camera,
  ClipboardPaste,
  ImagePlus,
  ChevronLeft,
  ShieldCheck,
} from "lucide-react";
import { Button } from "./components/ui/button";
import { PasswordInput } from "./components/ui/password";
import type { Info } from "./Accounts";

export type Preview = {
  token: string;
  received: number;
  total: number;
  rows: (Info & { duplicate: boolean })[];
};

export function Import({ back }: { back: (saved: number) => void }) {
  const [preview, setPreview] = useState<Preview>();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [mode, setMode] = useState<"qr" | "manual" | "camera">("qr");
  const [kind, setKind] = useState("totp");
  const video = useRef<HTMLVideoElement>(null);
  const done = preview && preview.received === preview.total;
  const count = preview?.rows.filter((r) => !r.duplicate).length ?? 0;
  useEffect(
    () => () => {
      void invoke("cancel").catch(() => {});
    },
    [],
  );
  useEffect(() => {
    if (mode !== "camera") return;
    let active = true,
      stream: MediaStream | undefined;
    async function start() {
      try {
        const camera = await navigator.mediaDevices.getUserMedia({
          video: { width: { ideal: 1280 }, height: { ideal: 720 } },
          audio: false,
        });
        if (!active || !video.current) {
          camera.getTracks().forEach((t) => t.stop());
          return;
        }
        stream = camera;
        video.current.srcObject = camera;
      } catch {
        if (active) {
          setError("Camera unavailable. Choose a QR image instead.");
          setMode("qr");
        }
      }
    }
    void start();
    return () => {
      active = false;
      stream?.getTracks().forEach((t) => t.stop());
    };
  }, [mode]);
  async function scan(source: string, input?: string) {
    if (busy || done) return;
    setBusy(true);
    setError("");
    try {
      const result = await invoke<Preview>("preview", { source, input });
      setPreview(result);
      setMode("qr");
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  function capture() {
    const v = video.current;
    if (!v?.videoWidth) {
      setError("Wait for the camera to start.");
      return;
    }
    const c = document.createElement("canvas");
    c.width = v.videoWidth;
    c.height = v.videoHeight;
    c.getContext("2d")!.drawImage(v, 0, 0);
    void scan("camera", c.toDataURL("image/jpeg", 0.93).split(",")[1]);
    c.width = 0;
  }
  async function confirm() {
    if (!preview || busy) return;
    setBusy(true);
    try {
      back(await invoke<number>("confirm", { token: preview.token }));
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  }
  function manual(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const data = new FormData(e.currentTarget);
    const get = (key: string) => String(data.get(key) ?? "").trim();
    const params = new URLSearchParams({
      secret: get("secret").replace(/\s/g, ""),
      issuer: get("issuer"),
      algorithm: get("algorithm"),
      digits: get("digits"),
    });
    params.set(kind === "totp" ? "period" : "counter", get("number"));
    const label = encodeURIComponent(get("name"));
    void scan(
      "text",
      "otpauth://" + kind + "/" + label + "?" + params.toString(),
    );
  }
  useEffect(() => {
    function paste(e: ClipboardEvent) {
      if (done || busy || mode !== "qr" || e.target instanceof HTMLInputElement)
        return;
      e.preventDefault();
      void scan("clipboard");
    }
    window.addEventListener("paste", paste);
    return () => window.removeEventListener("paste", paste);
  });
  return (
    <div className="flow">
      <div className="flex items-center gap-2">
        <Button size="icon" title="Cancel import" onClick={() => back(-1)}>
          <ChevronLeft />
        </Button>
        <h1>{preview ? "Import preview" : "Add accounts"}</h1>
      </div>
      {!done && (
        <>
          {!preview && (
            <div className="tabs">
              <Button
                aria-pressed={mode !== "manual"}
                onClick={() => setMode("qr")}
              >
                QR or URI
              </Button>
              <Button
                aria-pressed={mode === "manual"}
                onClick={() => setMode("manual")}
              >
                Manual key
              </Button>
            </div>
          )}
          {mode === "manual" ? (
            <form className="flow" autoComplete="off" onSubmit={manual}>
              <label>
                Issuer (optional)
                <input name="issuer" placeholder="GitHub" maxLength={80} />
              </label>
              <label>
                Account name
                <input
                  name="name"
                  placeholder="you@example.com"
                  required
                  maxLength={80}
                />
              </label>
              <label>
                Base32 secret key
                <PasswordInput
                  autoComplete="new-password"
                  name="secret"
                  required
                  maxLength={1024}
                />
              </label>
              <div className="columns">
                <label>
                  Type
                  <select
                    value={kind}
                    onChange={(e) => setKind(e.target.value)}
                  >
                    <option value="totp">TOTP</option>
                    <option value="hotp">HOTP</option>
                  </select>
                </label>
                <label>
                  Algorithm
                  <select name="algorithm">
                    {["SHA1", "SHA256", "SHA512"].map((a) => (
                      <option key={a}>{a}</option>
                    ))}
                  </select>
                </label>
                <label>
                  Digits
                  <select name="digits">
                    <option value="6">6 digits</option>
                    <option value="8">8 digits</option>
                  </select>
                </label>
              </div>
              <label>
                {kind === "totp" ? "Period (seconds)" : "Starting counter"}
                <input
                  key={kind}
                  type="number"
                  name="number"
                  min={kind === "totp" ? 1 : 0}
                  max={kind === "totp" ? 3600 : undefined}
                  defaultValue={kind === "totp" ? 30 : 0}
                  required
                />
              </label>
              <Button className="primary" disabled={busy} type="submit">
                Preview account
              </Button>
            </form>
          ) : mode === "camera" ? (
            <>
              <video
                ref={video}
                autoPlay
                playsInline
                muted
                className="rounded-xl w-full"
              />
              <Button className="primary" disabled={busy} onClick={capture}>
                Read QR code
              </Button>
              <Button onClick={() => setMode("qr")}>Stop camera</Button>
            </>
          ) : (
            <>
              <p>
                {preview
                  ? "Scan another QR code from the same export."
                  : "In Google Authenticator, choose Transfer accounts → Export accounts. Scan each QR code separately."}
              </p>
              <Button
                className="primary"
                disabled={busy}
                onClick={() => setMode("camera")}
              >
                <Camera />
                Scan with camera
              </Button>
              <div className="grid grid-cols-2 gap-2">
                <Button
                  className="surface"
                  disabled={busy}
                  onClick={() => scan("file")}
                >
                  <ImagePlus />
                  QR image
                </Button>
                <Button
                  className="surface"
                  disabled={busy}
                  onClick={() => scan("clipboard")}
                >
                  <ClipboardPaste />
                  Clipboard
                </Button>
              </div>
              <form
                className="flex gap-2"
                autoComplete="off"
                onSubmit={(e) => {
                  e.preventDefault();
                  const field = e.currentTarget.elements.namedItem(
                    "uri",
                  ) as HTMLInputElement;
                  void scan("text", field.value);
                  field.value = "";
                }}
              >
                <input
                  className="min-w-0 flex-1"
                  name="uri"
                  aria-label="Authenticator URI"
                  type="password"
                  autoComplete="new-password"
                  placeholder="Paste authenticator URI"
                  maxLength={65536}
                  required
                  onPaste={(e) => {
                    if (e.clipboardData.files.length) {
                      e.preventDefault();
                      void scan("clipboard");
                    }
                  }}
                />
                <Button className="surface" disabled={busy} type="submit">
                  Read
                </Button>
              </form>
              <small>
                Images and keys stay on this device. Remove any exported QR
                images and clipboard history after use.
              </small>
            </>
          )}
        </>
      )}
      {error && (
        <p role="alert" className="urgent">
          {error}
        </p>
      )}
      {busy && <small role="status">Processing locally…</small>}
      {preview && (
        <>
          <strong>
            {preview.received} of {preview.total} parts · {count} new
          </strong>
          {preview.rows.map((a, i) => (
            <div key={i} className="review">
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
          {done && (
            <Button
              className="primary"
              disabled={busy || count === 0}
              onClick={confirm}
            >
              <ShieldCheck />
              Import {count} {count === 1 ? "account" : "accounts"}
            </Button>
          )}
          <Button onClick={() => back(-1)}>Cancel import</Button>
        </>
      )}
    </div>
  );
}
