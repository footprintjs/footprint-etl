footprint-etl stands between your collecting scripts and your InfluxDB. Your scripts, your database and the tool that reads it stay as they are. A live screen shows what comes, what is missing, and why.

**Begin with [WITH-INFLUXDB.md](https://github.com/footprintjs/footprint-etl/blob/v0.1.1/WITH-INFLUXDB.md):** how to get it, try it with an invented database, use it with one script of your own, and go back.

| Computer | File |
|---|---|
| Linux, Intel or AMD | `linux-x86_64` |
| Linux, ARM | `linux-arm64` |
| Mac with an M chip | `mac-arm64` |
| Mac with Intel | `mac-x86_64` |

**This is a first version to try out, and no finished product.** It was tested with invented data only. Nobody has tried it with a real InfluxDB so far, and it has not run for days without a pause. Begin with one script that matters little, and if you can, with a test bucket.

**While it does not run, a script that saves through it cannot save.** Writing the old address back is all it takes to go back.

0.1.1 works exactly like 0.1.0. It adds the licences of five small parts that were missing in the packages. Whoever has 0.1.0 already need not change anything.
