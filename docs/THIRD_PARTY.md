# Third-Party Notices

`wow-casc` is released under the MIT License; see [../LICENSE](../LICENSE).
This file records third-party components included in the source tree or
distributed binary and points to the retained license texts under
[docs/licenses](licenses/).

## CascLib (vendored CASC engine)

- **Project:** CascLib (official repository by Ladislav Zezula)
- **Location:** `vendor/CascLib/`
- **Upstream:** <https://github.com/ladislav-zezula/CascLib>
- **Pinned commit:** `52f2edcfad3bf8ba5d88154ae6a1b79348fbe779`
- **Provenance:** 83 vendored files were verified byte-for-byte against this
  clean official checkout; no local source patches are recorded.
- **License:** MIT — full text retained in
  [CascLib-MIT.txt](licenses/CascLib-MIT.txt) and at
  `vendor/CascLib/LICENSE`:

```text
The MIT License (MIT)

Copyright (c) 2014 Ladislav Zezula

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

### Embedded third-party components inside `vendor/CascLib`

CascLib's build includes additional components with their own terms. The
original component headers remain in the vendored source; the complete
applicable grants are retained below and under `docs/licenses/`.

#### zlib 1.2.11

- **Location:** `vendor/CascLib/src/zlib/`
- **Copyright:** (C) 1995-2017 Jean-loup Gailly and Mark Adler
- **License:** zlib license; full text retained in
  [zlib-1.2.11.txt](licenses/zlib-1.2.11.txt).

#### SHA-1 implementation (BSD alternative elected)

- **Location:** `vendor/CascLib/src/hashes/sha1.cpp`, `sha1.h`
- **Copyright:** (c) 2003-2005, Jouni Malinen `<j@w1.fi>`
- **Election:** `wow-casc` elects the **BSD** alternative offered by the
  dual-license header (GPL version 2 or BSD license). The complete BSD
  3-clause terms are reproduced from the official wpa_supplicant 0.5.11
  README in
  [wpa_supplicant-0.5.11-BSD.txt](licenses/wpa_supplicant-0.5.11-BSD.txt).
- **Public-domain portions:** The file also carries the original public-domain
  SHA-1 notices by Steve Reid (`<sreid@sea-to-sky.net>`) and James H. Brown
  (`<jbrown@burgoyne.com>`), which remain in the vendored source.

#### OpenSSL AES / Rijndael code

- **Location:** `vendor/CascLib/src/overwatch/aes.cpp`, `aes.h`,
  `aes_local.h`
- **Copyright:** 2002-2020 The OpenSSL Project Authors
- **License:** OpenSSL license plus original SSLeay license; both full texts
  are retained in
  [OpenSSL-1.1.1w-LICENSE.txt](licenses/OpenSSL-1.1.1w-LICENSE.txt)
  (official OpenSSL 1.1.1w license file, including OpenSSL + SSLeay terms).
- **Rijndael public-domain notice:** `aes.cpp` also carries the following
  attribution and disclaimer for the Rijndael code by Vincent Rijmen, Antoon
  Bosselaers, and Paulo Barreto:

  ```text
  rijndael-alg-fst.c

  @version 3.0 (December 2000)

  Optimised ANSI C code for the Rijndael cipher (now AES)

  @author Vincent Rijmen
  @author Antoon Bosselaers
  @author Paulo Barreto

  This code is hereby placed in the public domain.

  THIS SOFTWARE IS PROVIDED BY THE AUTHORS ''AS IS'' AND ANY EXPRESS
  OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
  WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
  ARE DISCLAIMED.  IN NO EVENT SHALL THE AUTHORS OR CONTRIBUTORS BE
  LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
  CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
  SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR
  BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY,
  WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE
  OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE,
  EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
  ```

#### MD5 implementation

- **Location:** `vendor/CascLib/src/hashes/md5.cpp`, `md5.h`
- **Author:** Alexander Peslyak (Solar Designer), 2001
- **Notice:** Placed in the public domain with a permissive BSD-style
  fallback grant, reproduced in the source header (lines 11-23):

  ```text
  This software was written by Alexander Peslyak in 2001.  No copyright is
  claimed, and the software is hereby placed in the public domain.
  In case this attempt to disclaim copyright and place the software in the
  public domain is deemed null and void, then the software is
  Copyright (c) 2001 Alexander Peslyak and it is hereby released to the
  general public under the following terms:

  Redistribution and use in source and binary forms, with or without
  modification, are permitted.

  There's ABSOLUTELY NO WARRANTY, express or implied.
  ```

#### lookup3

- **Location:** `vendor/CascLib/src/jenkins/lookup3.c`, `lookup.h`
- **Author:** Bob Jenkins, May 2006
- **Notice:** Public domain, with no warranty, as stated in the source header:

  ```text
  lookup3.c, by Bob Jenkins, May 2006, Public Domain.
  ...
  You can use this free for any purpose.  It's in the public domain.
  It has no warranty.
  ```

## Rust dependencies

Rust crates resolved in `Cargo.lock` remain under their respective upstream
licenses, including any copyright and attribution notices required by those
licenses. A complete notice inventory for the distributed binary graph is
maintained in [THIRD_PARTY_RUST.md](THIRD_PARTY_RUST.md) and the retained
license texts under `docs/licenses/rust/`.

## Rust standard library

The release binary statically includes the Rust standard library
(`std`/`core`/`alloc`) from Rust 1.100.1 (`20ddd0171`, 2026-11-25). Its
copyright report and referenced license texts are retained under
`docs/licenses/rust-std/`:

- [COPYRIGHT-library.html](licenses/rust-std/COPYRIGHT-library.html) — Rust
  standard-library copyright report (including non-blanket license exceptions;
  MIT/Apache-2.0 alone is not a complete statement of every included
  component);
- [licenses/](licenses/rust-std/licenses/) — retained MIT, Apache-2.0,
  BSD-2-Clause, ISC, Unicode-3.0, and other referenced license texts.

## Microsoft C/C++ runtime (Windows)

Windows release builds statically link the Microsoft C/C++ runtime (static
CRT, `/MT`) through the project-local build configuration. The Microsoft
runtime and toolchain are separately licensed by Microsoft and are not
relicensed under the project's MIT license; redistributing binaries that embed
them is subject to the applicable Microsoft Visual Studio/redistributable
terms. No Microsoft EULA text is reproduced here.
