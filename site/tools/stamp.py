#!/usr/bin/env python3
"""Stamps index.html's links to style.css and main.js with a fingerprint of each file.

    python3 site/tools/stamp.py           write the stamps
    python3 site/tools/stamp.py --check   say whether they are up to date (exit 1 if not)

Why: the host lets a browser keep style.css and main.js for four hours, but asks for the page
itself afresh every time. Without a stamp, someone who visited shortly before a new version went
up gets the new page with the old styles and script. The stamp (?v=...) changes whenever the
file does, so the page always loads the files it was written for.

Run it after changing style.css or main.js, before committing.
"""
import hashlib
import os
import re
import sys

SITE = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..')
PAGE = os.path.join(SITE, 'index.html')
FILES = (('href', 'style.css'), ('src', 'main.js'))


def stamp_of(name):
    with open(os.path.join(SITE, name), 'rb') as f:
        return hashlib.sha256(f.read()).hexdigest()[:10]


def main():
    check = '--check' in sys.argv[1:]
    with open(PAGE, encoding='utf-8') as f:
        old = f.read()
    new = old
    for attr, name in FILES:
        pattern = re.compile(r'(%s=")%s(?:\?v=[0-9a-f]+)?(")' % (attr, re.escape(name)))
        new, count = pattern.subn(lambda m: m.group(1) + name + '?v=' + stamp_of(name) + m.group(2), new)
        if count != 1:
            sys.exit('index.html: expected one %s="%s", found %d' % (attr, name, count))
    if new == old:
        print('stamps are up to date')
        return
    if check:
        sys.exit('stamps are out of date: run python3 site/tools/stamp.py')
    with open(PAGE, 'w', encoding='utf-8') as f:
        f.write(new)
    print('index.html stamped')


if __name__ == '__main__':
    main()
