#!/usr/bin/env python3
"""Emit SHA-256 for every regular member of the development source archive."""
import hashlib
import sys
import tarfile

with tarfile.open(sys.argv[1]) as tar:
    for member in sorted(tar, key=lambda entry: entry.name):
        if member.isfile():
            with tar.extractfile(member) as stream:
                print(hashlib.file_digest(stream, "sha256").hexdigest(), "", member.name)
