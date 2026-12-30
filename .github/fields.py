"""Prints what is written in the form of a PDF, to check a copy saved by Velina with a program that is not."""

import sys

from pypdf import PdfReader

fields = PdfReader(sys.argv[1]).get_fields()
names = ["name", "code", "date", "total", "agree", "colour", "city", "notes", "place"]
print(" ".join(f"{name}={' '.join(str(fields[name].value).split())}" for name in names))
