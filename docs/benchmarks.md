# Benchmarks

<!-- Written by benchmarks/run.mjs --record, see CONTRIBUTING.md. -->

Every release, compared with SVGO's default preset on 300 files of each icon set.
Measured on: Apple M3 Pro with SVGO 4.0.1.

## Size

Negative numbers mean that the output of svgtidy is smaller.

| Version | Tabler | Lucide | Material Symbols | Simple Icons | Twemoji | Devicon | OpenMoji | Total |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 0.4.3 | -6.0% | +2.2% | +0.2% | -1.9% | -2.2% | -1.4% | -3.7% | -1.9% |
| 0.4.2 | -6.0% | +2.2% | +0.2% | -1.9% | -2.2% | -1.4% | -3.7% | -1.9% |
| 0.4.1 | -6.0% | +2.2% | +0.2% | -1.9% | -2.2% | -1.4% | -3.7% | -1.9% |
| 0.4.0 | -6.0% | +2.2% | +0.2% | -1.9% | -2.2% | -1.4% | -3.7% | -1.9% |
| 0.3.1 | -6.0% | +2.2% | +0.2% | -1.9% | -2.2% | -1.4% | -3.7% | -1.9% |
| 0.3.0 | -6.0% | +2.2% | +0.2% | -1.9% | -2.2% | -1.4% | -3.7% | -1.9% |
| 0.2.1 | -0.9% | +6.7% | +7.1% | +6.7% | +3.1% | +7.3% | +19.0% | +8.0% |
| 0.2.0 | -0.9% | +6.7% | +7.1% | +6.7% | +3.1% | +7.3% | +19.0% | +8.0% |

## Speed

How many times as fast as SVGO the command line program is, with a single thread. It uses all
cores unless told otherwise, so with many files the difference is larger. svgtidy repeats its plugins
since 0.3.0, as SVGO does with `multipass`.

| Version | SVGO | SVGO with `multipass` |
| :--- | ---: | ---: |
| 0.4.3 | 1.3x | 2.7x |
| 0.4.2 | 1.35x | 2.44x |
| 0.4.1 | 1.32x | 2.64x |
| 0.4.0 | 1.33x | 2.64x |
| 0.3.1 | 1.4x | 2.78x |
| 0.3.0 | 1.33x | 2.48x |
| 0.2.1 | 2.93x | 5.33x |
| 0.2.0 | 4.86x | 12.25x |
