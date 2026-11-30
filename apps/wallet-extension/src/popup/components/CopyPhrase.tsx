import { useEffect, useRef, useState } from 'react';

/** How long a copied seed phrase stays on the clipboard before the wallet clears it. */
export const PHRASE_CLIPBOARD_MS = 60_000;

/**
 * Copies the seed phrase to the clipboard and clears it a minute later.
 * The clear only replaces the clipboard if the popup is still open, so the
 * text next to the button says what a copy means rather than promising it.
 */
export function CopyPhrase({ phrase }: { phrase: string }) {
  const [copied, setCopied] = useState(false);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  useEffect(() => () => { if (timer.current) clearTimeout(timer.current); }, []);
  const copy = () => {
    navigator.clipboard.writeText(phrase).then(() => {
      setCopied(true);
      if (timer.current) clearTimeout(timer.current);
      timer.current = setTimeout(() => {
        setCopied(false);
        navigator.clipboard.writeText('').catch(() => undefined);
      }, PHRASE_CLIPBOARD_MS);
    }, () => undefined);
  };
  return (
    <div className="copy-phrase">
      <button type="button" className="mini" onClick={copy}>{copied ? 'Copied' : 'Copy phrase'}</button>
      <span className="muted small">{copied ? 'On the clipboard for one minute while this window stays open. Paste it only into a password manager.' : 'Any program on this computer can read the clipboard. Writing the words on paper is safer.'}</span>
    </div>
  );
}
