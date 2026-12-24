#!/usr/bin/env python3
"""Turn the files tests/rex_pipeline.py wrote into the tables the GPU pipeline report reads.

Name the flights in the order they flew. Each --series starts a new series.

    python3 tests/rex_pipeline_summary.py --runs DIR --out OUT --name gpu-pipeline \\
        --series d1-gpu0 d2-gpu1 d3-gpu1 d4-gpu0 --series d5-gpu0 d6-gpu1 d7-gpu1 d8-gpu0

It writes NAME.csv with one row per flight, NAME-cpu.csv with one row per second, NAME-samples.csv
with every sample and NAME-readings.csv with every reading. It prints the means of each series.
"""

import argparse
import csv
import json
from pathlib import Path
import statistics

WINDOW = 45e6  # microseconds of CPU sampling to report, as the earlier Rex flights
PROCESSES = ("saver", "server", "app")
SAMPLES = (
    "t_us,saver_cpu_ns,saver_pcore_ns,saver_energy_nj,saver_rss,saver_footprint,"
    "server_cpu_ns,server_energy_nj,app_cpu_ns,app_energy_nj,helper_cpu_ns,"
    "saver_instructions,saver_cycles,server_pcore_ns,server_instructions,server_cycles,"
    "app_pcore_ns,app_instructions,app_cycles"
).split(",")
READINGS = (
    "run,reading,t_us,clock_ns,saver_gpu_ns,app_gpu_ns,compositor_gpu_ns,gpu_energy_nj,"
    "compositor_cpu_s,user_ticks,system_ticks,idle_ticks,nice_ticks,battery_update_s,"
    "battery_load_sum_mw,battery_load_count,took_us"
).split(",")
# The saver's exit summary, copied as it printed them.
EXIT = (
    "pane_px format fresh_hz fresh_max_ms fresh_gt25 fresh_late expired_ticks resizes uploads "
    "upload_bytes shared_bytes paint_ms encode_ms write_ms gpu_frames gpu_ready_ms gpu_wait_ms "
    "gpu_loads gpu_failed"
).split()
MEANS = (
    "saver_pct server_pct app_pct sum_pct compositor_pct saver_w server_w app_w cpu_w gpu_w "
    "system_w saver_gpu_pct app_gpu_pct compositor_gpu_pct saver_peak_mib saver_footprint_mib "
    "other_cores"
).split()


def table(path):
    with open(path) as handle:
        return [{key: int(value) for key, value in row.items()} for row in csv.DictReader(handle)]


def rate(rows, column, scale=1e7):
    """A counter's rate between the first and last row.

    With the default scale a nanosecond counter gives percent of one core. With 1e9 a nanojoule
    counter gives watts and a count gives billions per second.
    """
    return (rows[-1][column] - rows[0][column]) / scale / ((rows[-1]["t_us"] - rows[0]["t_us"]) / 1e6)


def per(rows, top, bottom):
    return (rows[-1][top] - rows[0][top]) / (rows[-1][bottom] - rows[0][bottom])


def power_source(readings):
    """Only claim a source if every sampled reading identifies it."""
    states = [entry["battery"].get("ExternalConnected") for entry in readings]
    if any(v is True for v in states) and any(v is False for v in states):
        return "transition"
    if not states or any(type(state) is not bool for state in states):
        return "unknown"
    return "ac" if states[0] else "battery"


def power_minute(record):
    """Use just the complete minute bracketed by a flight on one power source."""
    readings = record["readings"]
    source = power_source(readings)
    start = record["meta"].get("minute_from")
    if start is None or source not in ("ac", "battery"):
        return source, None
    minutes = {entry["battery"]["UpdateTime"]: entry["battery"] for entry in readings}
    opened, closed = minutes.get(start), minutes.get(start + 60)
    if not opened or not closed:
        return source, None
    count = closed["SystemLoadAccumulatorCount"] - opened["SystemLoadAccumulatorCount"]
    load = closed["AccumulatedSystemLoad"] - opened["AccumulatedSystemLoad"]
    return source, load / count / 1e3 if count > 0 and load >= 0 else None


def flight(runs, label):
    """One flight's row, its one-second rows, its samples and its readings."""
    samples = table(runs / f"{label}.samples.csv")
    idle = table(runs / f"{label}.idle.csv")
    record = json.loads((runs / f"{label}.readings.json").read_text())
    meta = record["meta"]
    read = {entry["tag"]: entry for entry in record["readings"]}
    words = (runs / f"{label}.flight.txt").read_text().split()
    summary = dict(word.split("=", 1) for word in words if "=" in word)

    def between(a, b, pick):
        return pick(read[b]) - pick(read[a])

    def gpu_share(a, b, who):
        """Percent of the time between two readings that one process kept the GPU busy."""
        return between(a, b, lambda e: e["gpu_ns"][who]) / 1e7 / (between(a, b, lambda e: e["ns"]) / 1e9)

    def gpu_watts(a, b):
        return between(a, b, lambda e: e["gpu_energy"]["nj"]) / between(a, b, lambda e: e["ns"])

    # CPU shares cover the first 45 seconds of sampling. Energy, GPU time and the compositor cover
    # the time between the first and last readings, which is most of the flight.
    first = [row for row in samples if row["t_us"] <= WINDOW]
    steady = [row for row in first if row["t_us"] >= 1e6]
    whole = [row for row in samples if read["start"]["t_us"] <= row["t_us"] <= read["end"]["t_us"]]
    span = between("start", "end", lambda e: e["ns"]) / 1e9
    idle_span = between("idle_start", "idle_end", lambda e: e["ns"]) / 1e9

    ticks = [b - a for a, b in zip(read["start"]["host_ticks"], read["end"]["host_ticks"])]
    busy = (ticks[0] + ticks[1] + ticks[3]) / sum(ticks) * meta["cores"]
    compositor = between("start", "end", lambda e: e["compositor_cpu_s"]) / span
    pipeline = sum(rate(whole, f"{who}_cpu_ns") for who in PROCESSES) / 100

    power, system_w = power_minute(record)
    row = {
        "label": label,
        "setting": "phone" if "format=png8" in meta["settings"] else "desktop",
        "gpu": meta["settings"].split("gpu=")[1].split()[0],
        "first_sample_us": meta["first_sample_us"],
        "span_us": first[-1]["t_us"] - first[0]["t_us"],
        "steady_pct": sum(rate(steady, f"{who}_cpu_ns") for who in PROCESSES),
        "helper_pct": rate(first, "helper_cpu_ns"),
        "observer_pct": meta["observer_cpu_s"] / (samples[-1]["t_us"] / 1e6) * 100,
        "idle_server_pct": rate(idle, "server_cpu_ns"),
        "idle_app_pct": rate(idle, "app_cpu_ns"),
        "flight_span_us": whole[-1]["t_us"] - whole[0]["t_us"],
        "compositor_pct": compositor * 100,
        "idle_compositor_pct": between("idle_start", "idle_end", lambda e: e["compositor_cpu_s"]) / idle_span * 100,
        "machine_cores": busy,
        "other_cores": busy - pipeline - compositor,
        "gpu_w": gpu_watts("start", "end"),
        "idle_gpu_w": gpu_watts("idle_start", "idle_end"),
        "system_w": system_w,
        "power": power,
        "target_fps": summary.get("target_fps", "unknown"),
        # The saver's GPU time counts from its launch.
        "saver_gpu_pct": (read["end"]["gpu_ns"]["saver"] or 0) / 1e7 / (read["end"]["t_us"] / 1e6),
        "app_gpu_pct": gpu_share("start", "end", "app"),
        "compositor_gpu_pct": gpu_share("start", "end", "compositor"),
        "idle_compositor_gpu_pct": gpu_share("idle_start", "idle_end", "compositor"),
        "saver_peak_mib": max(r["saver_rss"] for r in samples) / 2**20,
        "saver_footprint_mib": max(r["saver_footprint"] for r in samples) / 2**20,
        "front": f'{meta["front_before"]}/{meta["front_after"]}',
    }
    counted = "saver_instructions" in whole[0]
    for who in PROCESSES:
        row[f"{who}_pct"] = rate(first, f"{who}_cpu_ns")
        row[f"flight_{who}_pct"] = rate(whole, f"{who}_cpu_ns")
        row[f"{who}_w"] = rate(whole, f"{who}_energy_nj", 1e9)
        if counted:
            row[f"{who}_ginstr_s"] = rate(whole, f"{who}_instructions", 1e9)
            row[f"{who}_gcycles_s"] = rate(whole, f"{who}_cycles", 1e9)
            row[f"{who}_ghz"] = per(whole, f"{who}_cycles", f"{who}_cpu_ns")
        if counted or who == "saver":
            row[f"{who}_pcore_share"] = per(whole, f"{who}_pcore_ns", f"{who}_cpu_ns")
    row["rex_pct"] = row["server_pct"] + row["app_pct"]
    row["sum_pct"] = row["saver_pct"] + row["rex_pct"]
    row["cpu_w"] = sum(row[f"{who}_w"] for who in PROCESSES)
    row.update((key, summary.get(key, "")) for key in EXIT)

    seconds = []
    for second in range(int(samples[-1]["t_us"] // 1e6) + 1):
        part = [r for r in samples if second * 1e6 <= r["t_us"] < (second + 1) * 1e6]
        after = next((r for r in samples if r["t_us"] >= (second + 1) * 1e6), None)
        if after:
            part.append(after)
        if len(part) < 2:
            continue
        shares = [rate(part, f"{who}_cpu_ns") for who in PROCESSES]
        seconds.append([second, part[-1]["t_us"] - part[0]["t_us"], *shares, sum(shares)])

    raw = [["idle", *(r.get(c, "") for c in SAMPLES)] for r in idle]
    raw += [["flight", *(r.get(c, "") for c in SAMPLES)] for r in samples]
    readings = []
    for entry in record["readings"]:
        battery = entry["battery"]
        readings.append([
            entry["tag"], entry["t_us"], entry["ns"], entry["gpu_ns"]["saver"], entry["gpu_ns"]["app"],
            entry["gpu_ns"]["compositor"], entry["gpu_energy"]["nj"], f'{entry["compositor_cpu_s"]:.2f}',
            *entry["host_ticks"], battery["UpdateTime"], battery["AccumulatedSystemLoad"],
            battery["SystemLoadAccumulatorCount"], entry["took_us"],
        ])
    return row, seconds, raw, readings


COLUMNS = (
    "run label series setting gpu first_sample_us span_us saver_pct server_pct app_pct rex_pct "
    "sum_pct steady_pct helper_pct observer_pct idle_server_pct idle_app_pct flight_span_us "
    "flight_saver_pct flight_server_pct flight_app_pct compositor_pct idle_compositor_pct "
    "machine_cores other_cores saver_w server_w app_w cpu_w gpu_w idle_gpu_w system_w "
    "saver_gpu_pct app_gpu_pct compositor_gpu_pct idle_compositor_gpu_pct saver_ginstr_s "
    "server_ginstr_s app_ginstr_s saver_gcycles_s server_gcycles_s app_gcycles_s saver_ghz "
    "server_ghz app_ghz saver_pcore_share server_pcore_share app_pcore_share saver_peak_mib "
    "saver_footprint_mib"
).split() + EXIT + ["front", "power", "target_fps"]


def text(value):
    if isinstance(value, float):
        return f"{value:.4f}"
    return "" if value is None else str(value)


def save(path, header, rows):
    with open(path, "w", newline="") as handle:
        writer = csv.writer(handle, lineterminator="\n")
        writer.writerow(header)
        writer.writerows([text(cell) for cell in row] for row in rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--runs", required=True, type=Path, help="where rex_pipeline.py wrote its files")
    parser.add_argument("--out", required=True, type=Path, help="directory for the four tables")
    parser.add_argument("--name", default="gpu-pipeline", help="what each table's name starts with")
    parser.add_argument("--series", action="append", nargs="+", required=True, metavar="LABEL",
                        help="one series of flights, in the order they flew")
    args = parser.parse_args()

    totals, seconds, raw, readings = [], [], [], []
    run = 0
    for series, labels in enumerate(args.series, 1):
        for label in labels:
            run += 1
            row, per_second, samples, read = flight(args.runs, label)
            row.update(run=run, series=series)
            totals.append(row)
            seconds += [[run, *line] for line in per_second]
            raw += [[run, *line] for line in samples]
            readings += [[run, *line] for line in read]

    args.out.mkdir(parents=True, exist_ok=True)
    save(args.out / f"{args.name}.csv", COLUMNS, ([row.get(c) for c in COLUMNS] for row in totals))
    save(args.out / f"{args.name}-cpu.csv",
         ["run", "second", "span_us", "saver_pct", "server_pct", "app_pct", "sum_pct"], seconds)
    save(args.out / f"{args.name}-samples.csv", ["run", "phase", *SAMPLES], raw)
    save(args.out / f"{args.name}-readings.csv", READINGS, readings)

    keys = ("series", "setting", "gpu", "power", "target_fps")
    print("\t".join((*keys, "flights", *MEANS)))
    groups = {}
    for row in totals:
        groups.setdefault(tuple(row[key] for key in keys), []).append(row)
    for group, rows in groups.items():
        cells = []
        for key in MEANS:
            values = [row[key] for row in rows if row[key] is not None]
            cells.append(f"{statistics.mean(values):.3f}" if values else "")
        print("\t".join((*map(str, group), str(len(rows)), *cells)))


if __name__ == "__main__":
    main()
