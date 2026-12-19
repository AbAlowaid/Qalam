// Read only the selected rectangle at print resolution. No pages or text
// leave the browser. OCR is optional and never writes directly to the PDF.
import { t } from './i18n.js';

const $ = id => document.getElementById(id);
const assets = new URL('../vendor/ocr/', import.meta.url).href;

async function recognize(canvas, language, signal, singleLine) {
  const { default: Tesseract } = await import('../vendor/ocr/tesseract.esm.min.js');
  if (signal.aborted) return;
  const worker = await Tesseract.createWorker(language, 1, {
    workerPath: assets + 'worker.min.js', workerBlobURL: false,
    corePath: assets + 'tesseract-core-lstm.wasm.js',
    langPath: assets, cacheMethod: 'none', errorHandler: () => {},
  });
  const stop = () => worker.terminate();
  if (signal.aborted) { stop(); return; }
  signal.addEventListener('abort', stop, { once: true });
  try {
    const result = await worker.recognize(canvas, { tessedit_pageseg_mode: singleLine ? '7' : '6' });
    if (result.data.confidence < 55) return null;
    return result.data.text.replace(/[\u200e\u200f\u202a-\u202e\u2066-\u2069]/g, '').trim();
  } finally {
    signal.removeEventListener('abort', stop);
    if (!signal.aborted) stop();
  }
}

export function reviewText(page, rect, block) {
  const dlg = $('reviewDialog'), input = $('reviewText'), preview = $('reviewPreview');
  const read = $('reviewRead'), apply = $('reviewApply'), note = $('reviewStatus');
  const languages = $('reviewLang'), controller = new AbortController();
  const { signal } = controller;
  const original = block && !block.corrupt ? block.text : '';
  input.value = original;
  languages.value = block?.dir === 'rtl' ? 'ara' : 'eng+ara';
  note.textContent = t('review.local');
  preview.width = preview.height = 1;
  const sync = () => {
    apply.disabled = !input.value.trim() || input.value.trim() === original;
    $('reviewCopy').disabled = !input.value.trim();
  };
  input.addEventListener('input', sync, { signal });
  $('reviewCopy').addEventListener('click', async () => {
    try { await navigator.clipboard.writeText(input.value); note.textContent = t('review.copied'); }
    catch { input.focus(); input.select(); }
  }, { signal });
  read.disabled = true;
  sync();
  dlg.returnValue = '';
  dlg.showModal();
  const outcome = new Promise(resolve => {
    dlg.addEventListener('close', () => {
      controller.abort();
      preview.width = preview.height = 1;
      resolve(dlg.returnValue === 'apply' ? input.value.trim() : null);
      input.value = '';
    }, { once: true });
  });
  const run = async () => {
    read.disabled = true;
    languages.disabled = true;
    const before = input.value;
    note.textContent = t('review.busy');
    try {
      const text = await recognize(preview, languages.value, signal, block ? !block.multiline : rect.w > rect.h * 6);
      if (signal.aborted) return;
      if (text && input.value === before) {
        input.value = text;
        sync();
        note.textContent = t('review.check');
      } else note.textContent = t(text ? 'review.kept' : 'review.none');
    } catch {
      if (!signal.aborted) note.textContent = t('review.failed');
    } finally {
      if (!signal.aborted) read.disabled = languages.disabled = false;
    }
  };
  read.addEventListener('click', run, { signal });
  languages.disabled = false;
  // Cap bitmap memory on phones and render the crop directly, never an
  // enlarged copy of the full page. The white margin helps tightly cut text.
  const scale = Math.min(5, 4000 / Math.max(rect.w, rect.h), Math.sqrt(5e6 / (rect.w * rect.h)));
  const buf = document.createElement('canvas');
  buf.width = Math.ceil(rect.w * scale) + 24;
  buf.height = Math.ceil(rect.h * scale) + 24;
  const task = page.render({ canvasContext: buf.getContext('2d'), viewport: page.getViewport({ scale }),
    transform: [1, 0, 0, 1, 12 - rect.x * scale, 12 - rect.y * scale] });
  signal.addEventListener('abort', () => task.cancel(), { once: true });
  task.promise.then(() => {
    if (signal.aborted) return;
    preview.width = buf.width; preview.height = buf.height;
    preview.getContext('2d').drawImage(buf, 0, 0);
    read.disabled = false;
    if (!original && !input.value) run();
  }).catch(() => { if (!signal.aborted) note.textContent = t('review.failed'); });
  return outcome;
}
