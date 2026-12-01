/**
 * The nonce that lets the page add its own `<style>` tags.
 *
 * The desktop app's Content Security Policy (`tauri.conf.json`) allows only
 * styles from the app's files, not `<style>` tags added at run time.
 * CodeMirror adds such tags. Without loosening the policy with
 * 'unsafe-inline', Tauri gives every `<style>` tag in `index.html` a random
 * nonce on each load and adds it to the policy; `index.html` has an empty
 * one for this. CodeMirror then puts the same nonce on its own tags.
 *
 * `undefined` in `npm run dev` and in the browser demo, where no policy
 * blocks the tags.
 */
export function styleNonce(): string | undefined {
  const tag = document.querySelector<HTMLStyleElement>("style[nonce]");
  // The browser hides the attribute after load; the property keeps it.
  return tag?.nonce || undefined;
}
