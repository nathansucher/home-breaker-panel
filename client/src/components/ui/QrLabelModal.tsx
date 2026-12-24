import { useId, useMemo, useState } from 'react';
import { createPortal } from 'react-dom';
import QRCode from 'qrcode';
import { Check, Copy, Printer, QrCode, X } from 'lucide-react';
import { Modal } from './Modal';

interface QrLabelModalProps {
  title: string;
  subtitle?: string;
  hashPath: string;
  onClose: () => void;
}

export function QrLabelModal({ title, subtitle, hashPath, onClose }: QrLabelModalProps) {
  const titleId = useId();
  const [copied, setCopied] = useState(false);

  const url = useMemo(() => {
    const base = `${window.location.origin}${window.location.pathname}`;
    const normalized = hashPath.startsWith('#') ? hashPath : `#${hashPath}`;
    return `${base}${normalized}`;
  }, [hashPath]);

  const qrSvg = useMemo(() => {
    try {
      const qr = QRCode.create(url, { errorCorrectionLevel: 'M' });
      const size = qr.modules.size;
      const quiet = 2;
      const total = size + quiet * 2;
      const rects: { x: number; y: number }[] = [];
      for (let y = 0; y < size; y++) {
        for (let x = 0; x < size; x++) {
          if (qr.modules.get(y, x)) {
            rects.push({ x: x + quiet, y: y + quiet });
          }
        }
      }
      return { total, rects };
    } catch {
      return null;
    }
  }, [url]);

  async function handleCopy() {
    try {
      await navigator.clipboard.writeText(url);
      setCopied(true);
      setTimeout(() => setCopied(false), 1800);
    } catch {
      // Clipboard may be unavailable on non-HTTPS origins.
    }
  }

  function renderLabelCard(forPrint: boolean) {
    if (!qrSvg) {
      return (
        <div className="rounded-xl border border-red-500/30 bg-red-500/10 p-4 text-xs text-red-600 dark:text-red-300">
          Could not generate QR code for this link (URL may be too long).
        </div>
      );
    }
    return (
      <div
        className={`flex items-center gap-4 rounded-xl border-2 border-slate-900 bg-white p-4 text-slate-900 ${
          forPrint ? 'max-w-sm' : ''
        }`}
      >
        <svg
          viewBox={`0 0 ${qrSvg.total} ${qrSvg.total}`}
          className="h-28 w-28 shrink-0 bg-white"
          shapeRendering="crispEdges"
          role="img"
          aria-label={`QR code for ${title}`}
        >
          <rect x={0} y={0} width={qrSvg.total} height={qrSvg.total} fill="#ffffff" />
          {qrSvg.rects.map((r) => (
            <rect key={`${r.x}-${r.y}`} x={r.x} y={r.y} width={1} height={1} fill="#000000" />
          ))}
        </svg>
        <div className="min-w-0 flex-1">
          <div className="text-[10px] font-semibold uppercase tracking-wider text-slate-500">
            Home Ops
          </div>
          <div className="mt-0.5 text-sm font-bold leading-snug">{title}</div>
          {subtitle && <div className="mt-0.5 text-xs text-slate-600">{subtitle}</div>}
          <div className="mt-2 break-all font-mono text-[9px] text-slate-500">{hashPath}</div>
        </div>
      </div>
    );
  }

  return (
    <>
      <Modal titleId={titleId} onClose={onClose} maxWidthClass="max-w-md">
        <div className="no-print mb-4 flex items-center justify-between">
          <div className="flex items-center gap-2">
            <QrCode className="h-5 w-5 text-amber-500" />
            <h2 id={titleId} className="text-base font-semibold">
              Printable QR Label
            </h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close"
            className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-100 dark:hover:bg-slate-800"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="space-y-4">
          {renderLabelCard(false)}

          <div className="flex items-center gap-2 rounded-lg border border-slate-200 bg-slate-50 px-3 py-2 text-[11px] dark:border-slate-800 dark:bg-slate-950/60">
            <span className="min-w-0 flex-1 truncate font-mono text-slate-600 dark:text-slate-300">
              {url}
            </span>
            <button
              type="button"
              onClick={handleCopy}
              className="inline-flex shrink-0 items-center gap-1 rounded px-2 py-1 font-medium text-amber-700 hover:bg-amber-500/15 dark:text-amber-300"
            >
              {copied ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
              {copied ? 'Copied' : 'Copy'}
            </button>
          </div>

          <div className="flex justify-end gap-2">
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg border border-slate-300 px-3.5 py-2 text-xs font-medium hover:bg-slate-100 dark:border-slate-700 dark:hover:bg-slate-800"
            >
              Close
            </button>
            <button
              type="button"
              disabled={!qrSvg}
              onClick={() => window.print()}
              className="inline-flex items-center gap-1.5 rounded-lg bg-amber-500 px-4 py-2 text-xs font-semibold text-slate-950 hover:bg-amber-400 disabled:opacity-50"
            >
              <Printer className="h-3.5 w-3.5" />
              Print Label
            </button>
          </div>
        </div>
      </Modal>

      {qrSvg &&
        createPortal(
          <div className="print-only p-8 bg-white text-black">{renderLabelCard(true)}</div>,
          document.body
        )}
    </>
  );
}
