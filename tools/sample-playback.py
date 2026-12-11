#!/usr/bin/env python3
"""Write a Linux process sample stream to CSV without sending player commands."""

import argparse
import csv
import os
import sys
import time
from collections.abc import Iterable
from pathlib import Path
from typing import NamedTuple


MEMORY_FIELDS = ("Pss", "Pss_Anon", "Pss_File", "Pss_Shmem", "Private_Dirty")


class ProcessSample(NamedTuple):
    start_ticks: int
    cpu_ticks: int
    threads: int
    rss_pages: int


def process_sample(process: Path) -> ProcessSample:
    stat = (process / "stat").read_text()
    # The comm field can contain spaces and closing parentheses.
    fields = stat.rsplit(") ", 1)[1].split()
    if fields[0] in {"X", "Z"}:
        raise ProcessLookupError("worker has exited")
    return ProcessSample(
        start_ticks=int(fields[19]),
        cpu_ticks=int(fields[11]) + int(fields[12]),
        threads=int(fields[17]),
        rss_pages=int(fields[21]),
    )


def parse_memory(lines: Iterable[str]) -> tuple[int | None, ...]:
    values: dict[str, int] = {}
    for line in lines:
        key, _, value = line.partition(":")
        if key in MEMORY_FIELDS:
            values[key] = int(value.split()[0])
    return tuple(values.get(key) for key in MEMORY_FIELDS)


def proportional_memory(process: Path) -> tuple[int | None, ...]:
    try:
        with (process / "smaps_rollup").open() as rollup:
            return parse_memory(rollup)
    except (PermissionError, FileNotFoundError, ProcessLookupError):
        return (None,) * len(MEMORY_FIELDS)


def descriptor_count(process: Path) -> int | None:
    try:
        with os.scandir(process / "fd") as descriptors:
            return sum(1 for _ in descriptors)
    except (PermissionError, FileNotFoundError, ProcessLookupError):
        return None


def sample(pid: int, interval_seconds: int, count: int, include_pss: bool) -> None:
    process = Path("/proc") / str(pid)
    ticks_per_second = os.sysconf("SC_CLK_TCK")
    bytes_per_page = os.sysconf("SC_PAGE_SIZE")
    previous = process_sample(process)
    started = previous_at = time.monotonic()
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(
        [
            "elapsed_s", "cpu_pct_one_core", "rss_kib", "pss_kib", "threads", "fds",
            "pss_anon_kib", "pss_file_kib", "pss_shmem_kib", "private_dirty_kib",
        ]
    )
    sys.stdout.flush()

    for measurement in range(1, count + 1):
        deadline = started + measurement * interval_seconds
        time.sleep(max(0.0, deadline - time.monotonic()))
        current = process_sample(process)
        measured_at = time.monotonic()
        if current.start_ticks != previous.start_ticks:
            raise ProcessLookupError("PID was reused during sampling")
        cpu_seconds = (current.cpu_ticks - previous.cpu_ticks) / ticks_per_second
        cpu_percent = 100.0 * cpu_seconds / (measured_at - previous_at)
        rss_kib = current.rss_pages * bytes_per_page // 1024
        memory = proportional_memory(process) if include_pss else (None,) * len(MEMORY_FIELDS)
        fds = descriptor_count(process)
        # A PID can disappear or be recycled during the optional /proc reads.
        if process_sample(process).start_ticks != current.start_ticks:
            raise ProcessLookupError("PID was reused during sampling")
        writer.writerow(
            [
                f"{measured_at - started:.3f}",
                f"{cpu_percent:.2f}",
                rss_kib,
                memory[0],
                current.threads,
                fds,
                *memory[1:],
            ]
        )
        sys.stdout.flush()
        previous, previous_at = current, measured_at


def positive_integer(value: str) -> int:
    number = int(value)
    if number < 1:
        raise argparse.ArgumentTypeError("expected a positive integer")
    return number


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pid", type=positive_integer, help="host PID of the worker")
    parser.add_argument("--interval", type=positive_integer, default=5, help="seconds")
    parser.add_argument("--samples", type=positive_integer, default=12)
    parser.add_argument("--pss", action="store_true", help="read PSS breakdown and private dirty memory")
    args = parser.parse_args()
    try:
        sample(args.pid, args.interval, args.samples, args.pss)
    except (OSError, ValueError, IndexError) as error:
        print(f"Sampling stopped: {error}", file=sys.stderr)
        return 1
    except KeyboardInterrupt:
        return 130
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
