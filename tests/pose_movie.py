#!/usr/bin/env python3
"""Read pose numbers and original sample times from a local portrait MP4 or MOV."""

import argparse
import csv
from fractions import Fraction
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile


def timestamps(packets, log, unit):
    # B-frames can put packets out of display order. A MOV edit can leave a
    # decoder reference outside the presentation (the D flag). Check the PTS
    # seen by the actual video filter before pairing any result with a time.
    expected = sorted(int(p["pts"]) for p in packets if "D" not in p["flags"])
    frame = re.compile(rb"Parsed_showinfo_\d+ [^\]]*\]\s*n:\s*(\d+)\s+pts:\s*(-?\d+)")
    times = []
    for line in log:
        match = frame.search(line)
        if match:
            index, pts = map(int, match.groups())
            if index != len(times) or index >= len(expected) or pts != expected[index]:
                raise ValueError("decoded frame disagrees with the original video timestamps")
            when = round((pts - expected[0]) * unit * 1_000_000)
            if times and when <= times[-1]:
                raise ValueError("video timestamps must increase")
            times.append(when)
    if not times or len(times) != len(expected):
        raise ValueError("incomplete frame timestamps, expected one image per displayed packet")
    return times


def decode(stream, reader):
    # --decode reads its stdin to EOF. Feed bounded batches, retaining only
    # numbers and '?' for unreadable samples. Never export individual frames.
    size = 384 * 240
    marks = []
    while True:
        data = stream.read(96 * size)
        if not data:
            return marks
        values = subprocess.check_output([reader, "--decode"], input=data, timeout=10).decode().splitlines()
        if len(values) * size != len(data):
            raise ValueError("expected one pose result per frame")
        marks.extend(values)


def samples(movie, reader):
    source = ["-protocol_whitelist", "file", "-f", "mov", "-i", movie.resolve(strict=True)]
    info = json.loads(subprocess.check_output([
        "ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries",
        "stream=time_base:packet=pts,flags", "-of", "json", *source]))
    if not info.get("streams"):
        raise ValueError("missing video stream")
    unit = Fraction(info["streams"][0]["time_base"])
    # Fit the width, preserve the cell shape, then read the top of the phone.
    filters = f"scale=384:-2,crop=384:240:0:0,format=gray,settb={unit},showinfo=checksum=0"
    command = ["ffmpeg", "-nostdin", "-hide_banner", "-nostats", "-v", "info", "-copyts", "-xerror",
               "-threads:v", "5", *source, "-map", "0:v:0", "-filter_threads", "2", "-vf", filters,
               "-fps_mode", "passthrough", "-f", "rawvideo", "pipe:1"]
    # Never let a full stderr pipe block the pixel stream. Discard the local
    # filter log after the check, including all file and container metadata.
    with tempfile.TemporaryFile() as log:
        with subprocess.Popen(command, stdout=subprocess.PIPE, stderr=log) as proc:
            try:
                marks = decode(proc.stdout, reader.resolve(strict=True))
            except BaseException:
                proc.kill()
                raise
        if proc.returncode:
            raise ValueError("video decoding failed, expected a portrait MOV or MP4")
        log.seek(0)
        times = timestamps(info["packets"], log, unit)
    if len(times) != len(marks):
        raise ValueError("incomplete video, refusing to shift pose numbers between frames")
    return zip(times, marks)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("movie", type=Path)
    parser.add_argument("reader", type=Path, help="compiled tests/pose_watch.swift")
    args = parser.parse_args()
    try:
        rows = samples(args.movie, args.reader)
    except (KeyError, OSError, ValueError, subprocess.SubprocessError, ZeroDivisionError) as error:
        parser.error(str(error))
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(("sample_us", "pose"))
    writer.writerows(rows)


if __name__ == "__main__":
    main()
