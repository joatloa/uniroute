---
title: Performance
description: What routing and the adapters cost.
icon: gauge
---

On Axum, Uniroute costs next to nothing. On Actix Web and Rocket, it adds 20 to 35 millionths of a second to each request. A handler that asks a database takes far longer than that.

The following benchmarks were run through GitHub Actions against the current implementation. They compare native framework handlers with equivalent handlers running through Uniroute's adapters, and measure the cost of the router independently of a server.

Run `cargo bench` to reproduce the benchmarks locally. Results depend on the machine and environment used for testing and should not be treated as universal performance guarantees.

## Router overhead

Measures the cost of routing requests through Uniroute without starting a server. The benchmark uses a router with 28 endpoints, two router-level middlewares, one endpoint middleware, and OpenAPI metadata on most endpoints.

| Benchmark | Time |
|---|---:|
| Static route | 926.92 ns |
| Parameterized route | 1.0434 µs |
| Not found | 607.80 ns |
| OpenAPI JSON | 676.13 ns |

These measurements isolate the router itself from network, server, and adapter overhead.

## Adapter overhead

Measures end-to-end request latency when routing a request through each framework natively or through its Uniroute adapter. Additional latency is the difference between the two measurements.

| Framework | Native | Uniroute | Additional latency | Relative overhead |
|---|---:|---:|---:|---:|
| Actix Web | 51.04 µs | 73.73 µs | 22.69 µs | +44.5% |
| Axum | 49.68 µs | 51.19 µs | 1.51 µs | +3.0% |
| Rocket | 53.93 µs | 88.38 µs | 34.45 µs | +63.9% |

## JSON response overhead

Measures request handling when the endpoint returns a JSON response, comparing each framework's native implementation against its Uniroute adapter.

| Framework | Native | Uniroute | Additional latency | Relative overhead |
|---|---:|---:|---:|---:|
| Actix Web | 48.99 µs | 71.21 µs | 22.22 µs | +45.4% |
| Axum | 49.22 µs | 48.98 µs | −0.24 µs | −0.5% |
| Rocket | 50.49 µs | 84.62 µs | 34.13 µs | +67.6% |

For Axum, the measured Uniroute result is marginally faster than the native result. Differences this small should be treated as measurement variation rather than a meaningful performance advantage.

## Concurrent throughput

The concurrent benchmarks measure throughput at different request counts. Values are in thousands of requests per second (`k req/s`). Each comparison shows **Native / Uniroute (relative throughput reduction)**.

The following JSON response concurrency results were available:

| Framework | 1 request | 10 requests | 100 requests | 500 requests |
|---|---:|---:|---:|---:|
| Axum | — / 19.05 | — / 65.79 | — / 93.35 | 93.00 / 86.17 (−7.3%) |
| Rocket | 18.13 / 11.23 (−38.1%) | 57.82 / 39.12 (−32.4%) | 78.48 / 54.82 (−30.1%) | 63.33 / 52.51 (−17.1%) |

Native Axum results were available only for 500 concurrent requests in the supplied results. Actix Web concurrency results and the regular-request concurrency results are not included here.

All benchmark results are specific to the machine and environment used for testing. They are useful for comparing implementations under the same conditions, but should not be treated as universal performance guarantees.
