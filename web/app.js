"use strict";
const $ = (id) => document.getElementById(id);
const icon = (name, button = false) =>
  '<svg width="16" height="16" aria-hidden="true" class="' +
  (button ? "cds--btn__icon" : "") +
  '"><use href="#' +
  name +
  '"/></svg>';
const mode = () => document.querySelector('input[name="mode"]:checked').value;
const queue = [];
let config,
  running = false,
  controller,
  device = null,
  sending = false;
const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function drawWaves() {
  const ns = "http://www.w3.org/2000/svg";
  for (let j = 0; j < 2; j++) {
    for (let i = 0; i < 35; i++) {
      const path = document.createElementNS(ns, "path");
      const y = i * 1.7;
      const form =
        j === 0
          ? "M0 " +
            (173 - y * 0.7) +
            " C250 " +
            (202 - y * 2.4) +
            ",290 " +
            (23 + y * 2.1) +
            ",488 " +
            (91 + y * 0.9) +
            " S790 " +
            (247 - y * 3.8) +
            ",960 " +
            (34 + y * 1.6)
          : "M0 " +
            (46 + y * 2) +
            " C165 " +
            (85 + y * 1.9) +
            ",294 " +
            (268 - y * 1.4) +
            ",491 " +
            (127 - y) +
            " S715 " +
            (-13 + y * 3.3) +
            ",960 " +
            (120 - y);
      path.setAttribute("d", form);
      path.setAttribute("stroke", "url(#wavecolor)");
      path.setAttribute("stroke-width", ".85");
      path.setAttribute("opacity", String((0.13 + (i / 35) ** 3 * 0.44) * (j ? 0.58 : 1)));
      path.setAttribute("fill", "none");
      $("waves").append(path);
    }
  }
}

function settings() {
  return {
    mode: mode(),
    quality: $("quality").value,
    framing: mode() === "video" ? $("framing").value : "fit",
    subtitles: mode() === "audio" ? "off" : $("subtitles").value,
  };
}

function showSettings() {
  const pcm = $("quality").querySelector('option[value="pcm"]');
  pcm.disabled = pcm.hidden = mode() !== "audio";
  if (pcm.hidden && $("quality").value === "pcm") $("quality").value = "best";
  const { mode: selectedMode, quality } = settings();
  for (const radio of document.querySelectorAll('input[name="mode"]')) {
    radio.parentElement.classList.toggle("cds--content-switcher--selected", radio.checked);
  }
  const [rate, ceiling, mp3] = config?.presets[quality] || [0, 2000, 320];
  const best = quality === "best";
  const aac = best ? 192 : 128;
  const rateLabel = best
    ? "Up to " + ceiling / 1000 + " Mbps"
    : rate.toLocaleString("en-US") + " kbps target";
  $("framingField").hidden = selectedMode !== "video";
  $("subtitleField").hidden = selectedMode === "audio";
  $("videoDetail").hidden = selectedMode === "audio";
  $("videoSpec").textContent = "MP4 · H.264 · 480 × 272";
  $("videoSpec").title = rateLabel + " with " + aac + " kbps AAC-LC stereo";
  $("audioSpec").textContent =
    selectedMode === "video"
      ? "AAC-LC · " + aac + " kbps · Stereo"
      : quality === "pcm"
        ? "WAV · 44.1 kHz · 16-bit"
        : best
          ? "Copy or 320 kbps MP3"
          : "MP3 · " + mp3 + " kbps · Stereo";
  $("hint").hidden = false;
  $("hint").textContent =
    selectedMode === "audio"
      ? quality === "pcm"
        ? "Uncompressed stereo uses about 635 MB per hour."
        : best
          ? "Keeps compatible MP3 and AAC audio without re-encoding."
          : "Extracts or converts audio to 44.1 kHz stereo."
      : rateLabel + " video with " + aac + " kbps AAC-LC audio.";
}

function bytes(value) {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let u = 0;
  while (value >= 1000 && u < units.length - 1) {
    u++;
    value /= 1000;
  }
  return (u ? value.toFixed(1) : value) + " " + units[u];
}

async function api(url, method = "GET", body, signal) {
  const response = await fetch("/api/" + url, {
    method,
    headers: { "X-PocketShift": "1" },
    body,
    signal,
  });
  if (!response.headers.get("content-type")?.includes("json")) {
    throw Error("Couldn't reach the encoder. Check the connection and try again.");
  }
  const result = await response.json();
  if (!response.ok) throw Error(result.error || "The encoder didn't accept this file.");
  return result;
}

function forget(row) {
  if (row.id) api("jobs/" + row.id, "DELETE").catch(() => {});
  row.id = null;
}

function remove(row) {
  if (running) return;
  forget(row);
  row.item.remove();
  queue.splice(queue.indexOf(row), 1);
  update();
}

function addFiles(files) {
  if (running) return;
  for (const file of files) {
    const item = document.createElement("li");
    item.className = "item";
    item.innerHTML =
      '<div class="thumb"></div><div class="info"><strong></strong><small></small>' +
      '<progress max="100" hidden aria-label="Conversion progress"></progress></div>' +
      '<a class="cds--btn cds--btn--ghost cds--btn--icon-only cds--btn--md save" hidden download>' +
      icon("download", true) +
      "</a>" +
      '<button class="cds--btn cds--btn--ghost cds--btn--icon-only cds--btn--md remove">' +
      icon("close", true) +
      "</button>";
    const row = {
      file,
      item,
      state: "new",
      progress: item.querySelector("progress"),
      small: item.querySelector("small"),
      link: item.querySelector("a"),
      button: item.querySelector("button"),
    };
    const title = item.querySelector("strong");
    title.textContent = title.title = file.name;
    row.button.setAttribute("aria-label", "Remove " + file.name);
    row.button.title = "Remove";
    row.button.onclick = () => remove(row);
    $("items").append(item);
    queue.push(row);
  }
  $("chooser").value = "";
  update();
}

function update() {
  const done = queue.filter((row) => row.state === "done");
  const fresh = queue.filter((row) => row.state === "new").length;
  const errors = queue.filter((row) => row.state === "error").length;
  const size = queue.reduce((total, row) => total + row.file.size, 0);
  $("empty").hidden = !!queue.length;
  $("filled").hidden = !queue.length;
  $("count").textContent = queue.length;
  $("total").textContent =
    queue.length + (queue.length === 1 ? " file" : " files") + " · " + bytes(size);
  $("batchStatus").textContent =
    done.length + " of " + queue.length + " converted" + (errors ? " · " + errors + " failed" : "");
  $("clear").disabled = running || !queue.length;
  $("options").disabled = $("reset").disabled = $("add").disabled = running;
  $("start").disabled = !config || !queue.length;
  const complete = queue.length > 0 && done.length === queue.length;
  const changed = complete && done.some((row) => different(row.options, settings()));
  $("start").hidden = complete && !running && !changed;
  $("start").classList.toggle("cds--btn--primary", !running);
  $("start").classList.toggle("cds--btn--danger", running);
  const action = running
    ? "Stop conversion"
    : changed
      ? "Convert with new settings"
      : errors && !fresh
        ? "Retry failed files"
        : "Start conversion";
  $("start").innerHTML = action + icon(running ? "stop" : "play", true);
  $("zip").hidden = !done.length || running;
  $("zip").classList.toggle("cds--btn--secondary", !$("start").hidden);
  $("zip").classList.toggle("cds--btn--primary", $("start").hidden);
  $("zip").href = "/api/archive?" + done.map((row) => row.id).join(",");
  $("send").hidden = !done.length || running || !device;
  $("send").disabled = sending;
  if (device) {
    $("send").title = "Copy to " + device.root + " · " + bytes(device.free) + " free";
  }
  for (const row of queue) {
    row.button.disabled = running;
    const isAudio = row.folder
      ? row.folder === "MUSIC"
      : mode() === "audio" ||
        (mode() === "auto" &&
          (row.file.type.startsWith("audio/") ||
            /\.(mp3|flac|m4a|m4b|opus|aac|wav|aiff?|oga|wma|ogg|ape|ac3|eac3|mka|wv|dts|dsf|tak|alac|aifc|amr|tta|caf)$/i.test(
              row.file.name,
            )));
    const thumb = row.item.querySelector(".thumb");
    thumb.classList.toggle("music", isAudio);
    thumb.innerHTML = icon(isAudio ? "audio" : "video");
    if (row.state === "new") row.small.textContent = bytes(row.file.size) + " · Queued";
    row.item.className = "item " + row.state;
  }
}

function different(previous, next) {
  return (
    previous.quality !== next.quality ||
    previous.mode !== next.mode ||
    previous.framing !== next.framing ||
    previous.subtitles !== next.subtitles
  );
}

async function convert(row, options, signal) {
  forget(row);
  row.state = "active";
  row.progress.hidden = false;
  row.progress.value = 0;
  row.small.textContent = "Preparing file…";
  update();
  const { file } = row;
  const meta = JSON.stringify({ ...options, name: file.name, size: file.size });
  const { id } = await api("jobs", "POST", meta, signal);
  row.id = id;
  let offset = 0;
  while (offset < file.size) {
    const chunk = file.slice(offset, offset + config.chunk);
    const reply = await api("jobs/" + id + "?" + offset, "POST", chunk, signal);
    offset = reply.offset;
    row.progress.value = (offset / file.size) * 100;
    row.small.textContent =
      (config.remote ? "Uploading " : "Loading ") + Math.floor(row.progress.value) + "%";
  }
  row.progress.removeAttribute("value");
  while (!signal.aborted) {
    const job = await api("jobs/" + id, "GET", undefined, signal);
    if (job.state === "error") throw Error(job.error);
    if (job.folder && !row.folder) {
      row.folder = job.folder;
      update();
    }
    if (job.state === "done") {
      row.state = "done";
      row.options = options;
      row.small.textContent =
        (job.preserved ? "Copied · " : "Ready · ") +
        (job.subtitled ? "Subtitled · " : "") +
        job.folder +
        "/" +
        job.name +
        " · " +
        bytes(job.size);
      row.link.href = "/api/jobs/" + id + "/file";
      row.link.download = job.name;
      row.link.title = "Download " + job.name;
      row.link.setAttribute("aria-label", row.link.title);
      row.link.hidden = false;
      return;
    }
    if (job.state === "encoding") {
      if (job.duration) row.progress.value = 100 * job.progress;
      row.small.textContent =
        "Converting to " +
        job.name.split(".").pop() +
        (job.duration ? " · " + Math.floor(job.progress * 100) + "%" : "…");
    } else {
      row.small.textContent = job.state === "waiting" ? "Waiting for encoder…" : "Reading tracks…";
    }
    await wait(420);
  }
  signal.throwIfAborted();
}

async function start() {
  if (running) {
    controller.abort();
    $("start").disabled = true;
    return;
  }
  const options = settings();
  if (queue.every((row) => row.state === "done")) {
    for (const row of queue) {
      if (different(row.options, options)) {
        row.folder = null;
        row.link.hidden = true;
        row.state = "new";
      }
    }
  }
  running = true;
  controller = new AbortController();
  const { signal } = controller;
  for (const row of queue) {
    if (signal.aborted) break;
    if (row.state === "done") continue;
    try {
      await convert(row, options, signal);
    } catch (error) {
      forget(row);
      row.folder = null;
      row.state = signal.aborted ? "new" : "error";
      row.small.textContent = error.message;
    }
    row.progress.hidden = true;
    update();
  }
  running = false;
  update();
}

// Keep earlier downloads available during batches that take several hours.
setInterval(
  () => {
    if (!running) return;
    for (const row of queue) {
      if (row.state === "done") api("jobs/" + row.id).catch(() => {});
    }
  },
  30 * 60 * 1000,
);

$("start").onclick = start;
$("guide").onclick = () => $("manual").showModal();
$("manual").onclick = (event) => {
  if (event.target === $("manual") && !event.target.matches(":hover")) $("manual").close();
};
$("clear").onclick = () => {
  queue.splice(0).forEach(forget);
  $("items").replaceChildren();
  update();
};
$("reset").onclick = () => {
  document.querySelector('[name="mode"][value="auto"]').checked = true;
  $("quality").value = "best";
  $("framing").value = "fit";
  $("subtitles").value = "auto";
  showSettings();
  update();
};

// Media Manager-style device handling: write straight to a connected PSP.
async function findDevice() {
  if (!config || config.remote) return;
  try {
    const { devices } = await api("devices");
    const next = devices.length === 1 ? devices[0] : null;
    if (next?.root !== device?.root || next?.free !== device?.free) {
      device = next;
      update();
    }
  } catch {
    /* The device list is optional. */
  }
}
setInterval(findDevice, 4000);
$("send").onclick = async () => {
  const ready = queue.filter((row) => row.state === "done");
  if (!device || !ready.length) return;
  sending = true;
  update();
  $("sendStatus").hidden = false;
  $("sendStatus").textContent = "Copying to " + device.root + "…";
  try {
    const body = JSON.stringify({ root: device.root, ids: ready.map((row) => row.id) });
    const { saved } = await api("send", "POST", body);
    $("sendStatus").textContent =
      "Copied " + saved.length + (saved.length === 1 ? " file" : " files") + " to the PSP. Eject it safely before unplugging.";
  } catch (error) {
    $("sendStatus").textContent = error.message;
  }
  sending = false;
  await findDevice();
  update();
};
$("options").onchange = () => {
  showSettings();
  update();
};
$("empty").onclick = $("add").onclick = () => $("chooser").click();
$("chooser").onchange = (e) => addFiles(e.target.files);
const panel = document.querySelector(".queue");
document.addEventListener("dragover", (event) => {
  event.preventDefault();
  if (!running) panel.classList.add("over");
});
document.addEventListener("dragleave", (event) => {
  if (!event.relatedTarget) panel.classList.remove("over");
});
document.addEventListener("drop", (event) => {
  event.preventDefault();
  panel.classList.remove("over");
  addFiles(event.dataTransfer.files);
});

drawWaves();
showSettings();
api("status")
  .then((info) => {
    config = info;
    $("engine").className = "ready";
    $("engine").lastElementChild.textContent = "Encoder ready";
    $("privacy").textContent = info.remote
      ? "Files are processed in your Cloud workspace."
      : "Files are processed locally on this computer.";
    showSettings();
    update();
    findDevice();
  })
  .catch(() => {
    $("engine").className = "off";
    $("engine").lastElementChild.textContent = "Encoder offline";
    $("privacy").textContent = "Encoder unavailable. Start PocketShift and reload this page.";
  });
