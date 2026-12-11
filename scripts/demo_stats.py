#!/usr/bin/env python3
"""Fill the local listening history with fictional plays and cover art.

Run this before opening Statistics in the app. Without --force an existing
history is left alone; --force backs it up first, and --restore puts it back.
"""

import argparse
import hashlib
import json
import os
import random
import struct
import sys
import time
import zlib
from pathlib import Path

DATA_DIR = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local" / "share")) / "goosemusic"
CACHE_DIR = Path(os.environ.get("XDG_CACHE_HOME", Path.home() / ".cache")) / "goosemusic"
HISTORY = DATA_DIR / "listening_history.json"
THUMBS = CACHE_DIR / "thumbnails" / "youtube"

CATALOG = [
    ("Midnight Drive", "Neon Harbor", "Afterglow", "Synthwave", 214),
    ("Paper Lanterns", "Neon Harbor", "Afterglow", "Synthwave", 188),
    ("Static Bloom", "Violet Static", "Signal Garden", "Dream Pop", 231),
    ("Glasshouse", "Violet Static", "Signal Garden", "Dream Pop", 197),
    ("Slow Orbit", "Aster Vale", "Gravity Well", "Ambient", 264),
    ("Event Horizon", "Aster Vale", "Gravity Well", "Ambient", 302),
    ("Cassette Summer", "The Low Tides", "Side B", "Indie Pop", 176),
    ("Saltwater", "The Low Tides", "Side B", "Indie Pop", 203),
    ("Copper Rain", "Mira Sol", "Weather Report", "Jazz", 247),
    ("Blue Hour", "Mira Sol", "Weather Report", "Jazz", 221),
    ("Golden Hour", "Mira Sol", "Weather Report", "Jazz", 258),
    ("Night Bus", "Kilo Ward", "Transit", "Lo-Fi", 168),
    ("Last Stop", "Kilo Ward", "Transit", "Lo-Fi", 184),
    ("Northern Lights", "Fjord", "Aurora", "Post-Rock", 341),
    ("Ice Sheet", "Fjord", "Aurora", "Post-Rock", 289),
    ("Hollow Coves", "Fern & Field", "Woodland", "Folk", 212),
    ("Wildflower", "Fern & Field", "Woodland", "Folk", 196),
    ("Neon Rain", "Osaka Ghost", "Night Market", "Electronic", 236),
    ("Arcade", "Osaka Ghost", "Night Market", "Electronic", 209),
    ("Dusty Vinyl", "The Saturday Club", "Sunday Sessions", "Soul", 253),
    ("Slow Dance", "The Saturday Club", "Sunday Sessions", "Soul", 228),
    ("Weightless", "Cloud Atlas", "Stratos", "Ambient", 317),
    ("Drifting", "Cloud Atlas", "Stratos", "Ambient", 275),
    ("First Light", "Harbor Lights", "Daybreak", "Indie Rock", 219),
    ("Fireworks", "Harbor Lights", "Daybreak", "Indie Rock", 194),
]


def color_for(key):
    digest = hashlib.sha256(key.encode()).digest()
    return digest[0], digest[1], digest[2]


def png(seed, key):
    width = height = 96
    base = color_for(key)
    rows = bytearray()
    for y in range(height):
        rows.append(0)
        for x in range(width):
            shade = 0.55 + 0.45 * ((x // 12 + y // 12) % 2)
            rows.extend(
                (
                    min(255, int(base[0] * shade)),
                    min(255, int(base[1] * shade)),
                    min(255, int(base[2] * shade)),
                )
            )

    def chunk(kind, payload):
        return (
            struct.pack(">I", len(payload))
            + kind
            + payload
            + struct.pack(">I", zlib.crc32(kind + payload) & 0xFFFFFFFF)
        )

    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(bytes(rows), 9))
        + chunk(b"IEND", b"")
    )


def slug(name):
    return name.lower().replace(" ", "-").replace("&", "and")


def write_art(ids):
    THUMBS.mkdir(parents=True, exist_ok=True)
    for item_id in ids:
        (THUMBS / f"{item_id}.png").write_bytes(png(item_id, item_id))


def build_records(days=45):
    rng = random.Random(20261210)
    now = int(time.time())
    weights = [3.2, 2.6, 2.0, 1.8, 1.5, 1.4, 1.3, 1.2, 1.1] + [1.0] * (
        len(CATALOG) - 9
    )
    records = []
    ids = set()
    for day_offset in range(days, -1, -1):
        day = now - day_offset * 86400
        count = rng.randint(4, 18)
        for _ in range(count):
            track = rng.choices(CATALOG, weights=weights, k=1)[0]
            title, artist, album, genre, duration = track
            track_id = f"demo-{slug(title)}"
            artist_id = f"artist-{slug(artist)}"
            album_id = f"album-{slug(album)}"
            ids.update((track_id, artist_id, album_id))
            hour_weights = [
                1, 1, 1, 1, 1, 2, 4, 6, 7, 7, 8, 8,
                7, 7, 8, 9, 10, 11, 12, 10, 8, 5, 3, 2,
            ]
            hour = rng.choices(range(24), weights=hour_weights)[0]
            started = day - (day % 86400) + hour * 3600 + rng.randint(0, 3500)
            listened = rng.randint(max(30, duration // 2), duration)
            reason = rng.choices(["Completed", "Skipped", "Stopped"], weights=[80, 14, 6])[0]
            records.append(
                {
                    "track_key": f"youtube:{track_id}",
                    "provider_id": track_id,
                    "dedup_key": f"{title}|{artist}",
                    "title": title,
                    "artists": [artist],
                    "artist_ids": [artist_id],
                    "album": {"name": album, "id": album_id},
                    "genres": [genre],
                    "source": "YouTube",
                    "duration_secs": duration,
                    "started_at": started,
                    "ended_at": started + listened,
                    "listened_secs": listened,
                    "end_reason": reason,
                }
            )
    records.sort(key=lambda record: record["started_at"], reverse=True)
    return records, ids


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--force", action="store_true", help="back up and replace an existing history"
    )
    parser.add_argument(
        "--restore", action="store_true", help="restore the history backed up by --force"
    )
    args = parser.parse_args()

    backup = HISTORY.with_suffix(".demo-backup.json")
    if args.restore:
        if not backup.exists():
            print(f"No backup found at {backup}")
            return 1
        HISTORY.write_bytes(backup.read_bytes())
        print(f"Restored {HISTORY} from {backup}")
        return 0

    if HISTORY.exists() and not args.force:
        print(f"Refusing to overwrite {HISTORY}; pass --force to replace it.")
        return 1

    records, ids = build_records()
    DATA_DIR.mkdir(parents=True, exist_ok=True)
    if HISTORY.exists():
        backup.write_bytes(HISTORY.read_bytes())
        print(f"Backed up existing history to {backup}")
    HISTORY.write_text(
        json.dumps({"records": records}, indent=2, ensure_ascii=False) + "\n"
    )
    write_art(ids)

    hours = sum(record["listened_secs"] for record in records) / 3600
    print(f"Wrote {len(records)} plays ({hours:.1f} h) to {HISTORY}")
    print(f"Wrote {len(ids)} cover images to {THUMBS}")
    print("Open Statistics from the palette (Views) or Settings.")
    print("Enable collection in Settings to hide the off notice.")
    print("Run with --restore to put the previous history back.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
