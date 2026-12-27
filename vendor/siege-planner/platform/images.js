// The Overlay's adapter for images (spec 0006). Written here, not copied from
// the Siege Planner: besides pasted, dropped and picked images it receives
// the picture the app takes of the game window on a press of the Module's
// hotkey (siege_planner.rs).
//
// Contract with the Rust side: the event `siege-planner://picture`
// ({ width, height, blank }) says a picture is ready; `take_siege_picture`
// returns it once, as the bytes of a BMP file (empty: none).

const tauri = window.__TAURI__;
const log = (message) => void tauri?.core.invoke('log_message', { message }).catch(() => {});

/** @returns {Promise<{ pixels: {width:number,height:number,data:Uint8ClampedArray}, bitmap: ImageBitmap }>} */
export async function decodeImage(blob) {
  const bitmap = await createImageBitmap(blob);
  const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
  const ctx = canvas.getContext('2d', { willReadFrequently: true });
  ctx.drawImage(bitmap, 0, 0);
  const { data } = ctx.getImageData(0, 0, bitmap.width, bitmap.height);
  return { pixels: { width: bitmap.width, height: bitmap.height, data }, bitmap };
}

export async function loadPixels(url) {
  const res = await fetch(url);
  if (!res.ok) throw new Error(`Could not load ${url} (${res.status})`);
  return (await decodeImage(await res.blob())).pixels;
}

/** A canvas showing one rectangle of the screenshot. */
export function cropCanvas(bitmap, rect, width, height) {
  const canvas = document.createElement('canvas');
  canvas.width = width;
  canvas.height = height;
  canvas.getContext('2d').drawImage(bitmap, rect.x, rect.y, rect.w, rect.h, 0, 0, width, height);
  return canvas;
}

const BLANK =
  'The picture of the game is a single colour. The game probably runs in exclusive fullscreen: set its display mode to Windowed Fullscreen and press the hotkey again.';

/** Takes the waiting picture of the game window, if there is one. */
async function takePicture(onImage, blank) {
  const notice = document.getElementById('notice');
  try {
    const bytes = await tauri.core.invoke('take_siege_picture');
    const size = bytes?.byteLength ?? bytes?.length ?? 0;
    if (!size) return;
    if (notice) {
      notice.textContent = blank ? BLANK : '';
      notice.hidden = !blank;
    }
    if (blank) return;
    log(`siege planner: page took the picture (${Math.round(size / 1024)} KB)`);
    onImage(new Blob([bytes], { type: 'image/bmp' }));
  } catch (error) {
    log(`siege planner: could not take the picture: ${error}`);
  }
}

/**
 * Calls onImage(blob) for the picture of each hotkey press, and when the user
 * pastes an image (Ctrl+V), drops an image file on the page, or picks one
 * with the given file input.
 */
export function onScreenshot(fileInput, onImage) {
  const firstImage = (files) => [...files].find((f) => f.type.startsWith('image/'));

  if (tauri) {
    tauri.event
      .listen('siege-planner://picture', (event) => takePicture(onImage, !!event.payload?.blank))
      .catch((error) => log(`siege planner: cannot listen for pictures: ${error}`));
    // A press that came before the page had loaded.
    takePicture(onImage, false);
  }

  document.addEventListener('paste', (event) => {
    const file = firstImage(event.clipboardData?.files ?? []);
    if (!file) return;
    event.preventDefault();
    onImage(file);
  });

  document.addEventListener('dragover', (event) => {
    if (event.dataTransfer?.types.includes('Files')) event.preventDefault();
  });
  document.addEventListener('drop', (event) => {
    const file = firstImage(event.dataTransfer?.files ?? []);
    if (!file) return;
    event.preventDefault();
    onImage(file);
  });

  fileInput.addEventListener('change', () => {
    const file = firstImage(fileInput.files);
    fileInput.value = '';
    if (file) onImage(file);
  });
}
