"""Local HTTP front end. One encoding worker, opaque temporary jobs, no third-party services."""

from __future__ import annotations

import json
import os
import re
import secrets
import shutil
import tempfile
import threading
import time
import webbrowser
import zipfile
import zipimport
from concurrent.futures import ThreadPoolExecutor
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import quote, urlsplit

import media
import devices

ASSETS = {
    "/": ("index.html", "text/html; charset=utf-8"),
    "/style.css": ("style.css", "text/css"),
    "/app.js": ("app.js", "text/javascript"),
    "/console.svg": ("console.svg", "image/svg+xml"),
    "/icon.svg": ("icon.svg", "image/svg+xml"),
    "/carbon.css": ("carbon.css", "text/css"),
    "/plex-300.woff2": ("plex-300.woff2", "font/woff2"),
    "/plex-400.woff2": ("plex-400.woff2", "font/woff2"),
    "/plex-600.woff2": ("plex-600.woff2", "font/woff2"),
}


def asset(name: str) -> bytes:
    if isinstance(__loader__, zipimport.zipimporter):
        return __loader__.get_data("web/" + name)
    return (Path(__file__).parent / "web" / name).read_bytes()


CHUNK = 4 * 1024**2
TTL = 2 * 60 * 60


class Job:
    def __init__(self, root, payload):
        self.name = payload["name"]
        self.total = payload["size"]
        if not isinstance(self.name, str) or not 1 <= len(self.name) <= 512:
            raise media.MediaError("Invalid filename.")
        if not isinstance(self.total, int) or self.total <= 0:
            raise media.MediaError("This file is empty.")
        if self.total + 64 * 1024**2 > shutil.disk_usage(root).free:
            raise media.MediaError("Not enough temporary space. Try the command-line tool locally.")
        self.settings = media.Settings(
            payload["mode"], payload["quality"], payload["framing"], payload.get("subtitles", "auto")
        )
        self.id = secrets.token_hex(16)
        self.directory = root / self.id
        self.directory.mkdir()
        # Some raw bitstreams need a suffix to disambiguate the demuxer.
        suffix = Path(self.name).suffix.lower()
        if not re.fullmatch(r"\.[a-z0-9-]{1,10}", suffix):
            suffix = ""
        self.source = self.directory / ("source" + suffix)
        self.result = self.directory / "output"
        self.thumbnail = media.thumbnail_path(self.result)
        self.lock = threading.Lock()
        self.cancelled = threading.Event()
        self.touched = time.monotonic()
        self.status = {"state": "upload", "progress": 0, "offset": 0}

    def upload(self, offset, body, pool):
        with self.lock:
            if (
                self.cancelled.is_set()
                or self.status["state"] != "upload"
                or self.status["offset"] != offset
                or offset + len(body) > self.total
            ):
                raise media.MediaError("Unexpected chunk position. Retry the file.")
            with self.source.open("ab") as dest:
                dest.write(body)
            self.status["offset"] += len(body)
            if self.status["offset"] == self.total:
                self.status["state"] = "waiting"
                pool.submit(self.convert)

    def convert(self):
        with self.lock:
            try:
                if self.cancelled.is_set():
                    return
                self.status["state"] = "reading"
                plan = media.plan_for(media.probe(self.source), self.name, self.settings)
                self.status.update(
                    state="encoding",
                    folder=plan.folder,
                    name=media.output_stem(self.name) + plan.extension,
                    duration=plan.duration,
                    fps=plan.fps,
                    preserved=plan.preserved,
                    subtitled=plan.subtitled,
                )
                media.encode(
                    self.source,
                    self.result,
                    plan,
                    lambda fraction: self.status.update(progress=fraction),
                    self.cancelled,
                )
                self.status.update(
                    state="done",
                    size=self.result.stat().st_size,
                    thumbnail=self.thumbnail.is_file(),
                )
            except media.Cancelled:
                pass
            except (media.MediaError, OSError) as exc:
                self.status.update(state="error", error=str(exc))
            except Exception:
                self.status.update(state="error", error="Conversion failed. Check the source file.")
                raise
            finally:
                self.source.unlink(missing_ok=True)
                if self.status["state"] != "done":
                    self.result.unlink(missing_ok=True)
                    self.thumbnail.unlink(missing_ok=True)
                self.touched = time.monotonic()
                if self.cancelled.is_set():
                    shutil.rmtree(self.directory, ignore_errors=True)

    def remove(self):
        self.cancelled.set()
        # A running encoder cleans up in its finally block.
        with self.lock:
            shutil.rmtree(self.directory, ignore_errors=True)


class EncoderServer(ThreadingHTTPServer):
    def __init__(self, address, root, preview_host=""):
        super().__init__(address, Handler)
        self.root = root
        self.preview_host = preview_host
        self.jobs = {}
        self.registry_lock = threading.Lock()
        self.pool = ThreadPoolExecutor(max_workers=1)
        self.last_cleanup = 0

    def service_actions(self):
        now = time.monotonic()
        if now - self.last_cleanup < 60:
            return
        self.last_cleanup = now
        with self.registry_lock:
            expired = [
                self.jobs.pop(key)
                for key, job in list(self.jobs.items())
                if now - job.touched > TTL
                and job.status["state"] not in ("reading", "waiting", "encoding")
            ]
        for job in expired:
            job.remove()

    def server_close(self):
        super().server_close()
        for job in list(self.jobs.values()):
            job.cancelled.set()
        self.pool.shutdown(wait=True, cancel_futures=True)


class Handler(BaseHTTPRequestHandler):
    server_version = "PocketShift"
    timeout = 120

    def log_message(self, fmt, *args):
        # Don't log temporary download URLs.
        pass

    def headers_for(self, code, kind, length=None, name=None):
        self.send_response(code)
        self.send_header("Content-Type", kind)
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Referrer-Policy", "no-referrer")
        policy = "default-src 'self'; object-src 'none'; base-uri 'none'"
        if not self.server.preview_host:
            policy += "; frame-ancestors 'self'"
        self.send_header("Content-Security-Policy", policy)
        if length is not None:
            self.send_header("Content-Length", str(length))
        if name:
            self.send_header("Content-Disposition", "attachment; filename*=UTF-8''" + quote(name))
        self.end_headers()

    def respond(self, value, code=200):
        data = json.dumps(value).encode()
        self.headers_for(code, "application/json", len(data))
        self.wfile.write(data)

    def body(self, limit):
        length = int(self.headers.get("Content-Length", "0"))
        if not 0 < length <= limit:
            raise media.MediaError("Missing or oversized request.")
        data = self.rfile.read(length)
        if len(data) != length:
            # The browser closed the connection when cancelling an upload.
            raise ConnectionResetError()
        return data

    def job(self, key):
        with self.server.registry_lock:
            job = self.server.jobs.get(key)
            if not job:
                raise media.MediaError("This session has expired. Convert the file again.")
            job.touched = time.monotonic()
            return job

    def download(self, job):
        with job.lock:
            with job.result.open("rb") as src:
                content_type = {
                    ".MP4": "video/mp4",
                    ".M4A": "audio/mp4",
                    ".MP3": "audio/mpeg",
                    ".WAV": "audio/wav",
                }
                self.headers_for(
                    200,
                    content_type[Path(job.status["name"]).suffix],
                    job.status["size"],
                    job.status["name"],
                )
                shutil.copyfileobj(src, self.wfile, 1024**2)

    def archive(self, keys):
        jobs = [self.job(key) for key in dict.fromkeys(keys)]
        if not jobs or any(j.status["state"] != "done" for j in jobs):
            raise media.MediaError("The selected outputs aren't ready.")
        self.headers_for(200, "application/zip", name="PocketShift.zip")
        taken = set()
        # Write directly to the HTTP stream without building another copy on disk.
        with zipfile.ZipFile(self.wfile, "w", compression=zipfile.ZIP_STORED) as archive:
            for job in jobs:
                with job.lock:
                    original = Path(job.status["name"])
                    name = media.unique_name(original.stem, original.suffix, taken)
                    archive.write(job.result, job.status["folder"] + "/" + name)
                    if job.status.get("thumbnail") and job.thumbnail.is_file():
                        thumb = media.thumbnail_path(Path(name)).name
                        archive.write(job.thumbnail, job.status["folder"] + "/" + thumb)

    def send(self, payload):
        """Copy finished results straight into a connected PSP's VIDEO and MUSIC folders."""
        from pocketshift import publish

        if self.server.preview_host:
            raise media.MediaError("Sending to a device is only available in the local app.")
        found = {str(d.root): d for d in devices.find()}
        device = found.get(payload.get("root"))
        if not device:
            raise media.MediaError("The PSP is no longer connected. Reconnect it and try again.")
        jobs = [self.job(key) for key in dict.fromkeys(payload.get("ids", []))]
        if not jobs or any(j.status["state"] != "done" for j in jobs):
            raise media.MediaError("The selected outputs aren't ready.")
        needed = sum(j.status["size"] for j in jobs) + 1024**2
        if needed > device.free:
            raise media.MediaError("Not enough free space on the PSP storage.")
        saved = []
        for job in jobs:
            with job.lock:
                folder = device.root / job.status["folder"]
                folder.mkdir(exist_ok=True)
                with tempfile.TemporaryDirectory() as work:
                    name = Path(job.status["name"])
                    temp = Path(work) / ("pending" + name.suffix)
                    shutil.copyfile(job.result, temp)
                    if job.status.get("thumbnail") and job.thumbnail.is_file():
                        shutil.copyfile(job.thumbnail, media.thumbnail_path(temp))
                    result = publish(temp, folder, name.name, name.suffix, shutil.move)
                saved.append(f"{job.status['folder']}/{result.name}")
        return {"saved": saved}

    def route(self):
        host = self.headers.get("Host", "").lower().split(":")[0]
        if not self.server.preview_host and host not in ("localhost", "127.0.0.1"):
            return self.respond({"error": "Unrecognized host."}, 403)
        if self.command != "GET" and self.headers.get("X-PocketShift") != "1":
            return self.respond({"error": "Invalid request."}, 403)
        url = urlsplit(self.path)
        if self.command == "GET":
            if url.path in ASSETS:
                filename, kind = ASSETS[url.path]
                data = asset(filename)
                self.headers_for(200, kind, len(data))
                return self.wfile.write(data)
            if url.path == "/api/status":
                return self.respond(
                    {
                        "remote": bool(self.server.preview_host),
                        "presets": media.PRESETS,
                        "chunk": CHUNK,
                    }
                )
            if url.path == "/api/archive":
                return self.archive(url.query.split(","))
            if url.path == "/api/devices":
                found = [] if self.server.preview_host else devices.find()
                return self.respond({"devices": [d.as_json() for d in found]})
        if self.command == "POST" and url.path == "/api/send":
            return self.respond(self.send(json.loads(self.body(65536))))
        if self.command == "POST" and url.path == "/api/jobs":
            payload = json.loads(self.body(8192))
            with self.server.registry_lock:
                job = Job(self.server.root, payload)
                self.server.jobs[job.id] = job
            return self.respond({"id": job.id})
        match = re.fullmatch(r"/api/jobs/([a-f0-9]{32})(/file)?", url.path)
        if match:
            job = self.job(match[1])
            if self.command == "DELETE":
                with self.server.registry_lock:
                    self.server.jobs.pop(job.id, None)
                job.remove()
                return self.respond({})
            if self.command == "POST":
                job.upload(int(url.query), self.body(CHUNK), self.server.pool)
            if match[2] and job.status["state"] == "done":
                return self.download(job)
            return self.respond(job.status.copy())
        return self.respond({"error": "Not found."}, 404)

    def do_GET(self):
        try:
            self.route()
        except (BrokenPipeError, ConnectionResetError, TimeoutError):
            pass
        except media.MediaError as exc:
            self.respond({"error": str(exc)}, 400)
        except (ValueError, TypeError, KeyError):
            self.respond({"error": "Invalid conversion request."}, 400)
        except OSError:
            self.respond({"error": "Temporary storage unavailable. Check free space."}, 500)

    do_POST = do_DELETE = do_GET


def serve(port, launch):
    host = os.environ.get("CODEX_PREVIEW_HOST", "")
    address = ("0.0.0.0" if host else "127.0.0.1", port)
    with tempfile.TemporaryDirectory(prefix="pocketshift-") as work:
        with EncoderServer(address, Path(work), host) as server:
            url = f"http://127.0.0.1:{server.server_port}/"
            print(f"PocketShift is running at {url}\nPress Ctrl+C to quit.", flush=True)
            if launch:
                webbrowser.open(url)
            server.serve_forever()
