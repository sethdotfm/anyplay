# Streams

Press OPEN, then OPEN STREAM. Type the URL and press OPEN STREAM.

| Protocol | URL | Notes |
| --- | --- | --- |
| SRT, CALLER | `srt://host:port` | AnyPlay connects to the sender |
| SRT, LISTENER | `srt://:port` | AnyPlay waits for the sender |
| RTSP | `rtsp://user:password@host/path` | TCP or UDP. The usual port is 554 |
| RTMP | `rtmp://host/app/key` | PULL gets the stream from a server. LISTEN waits for one sender. The usual port is 1935 |
| RTMPS | `rtmps://host/app/key` | The usual port is 443. PULL only |

HLS and DASH are not supported.

## SRT options

| Option | Notes |
| --- | --- |
| LATENCY | In milliseconds. The start value is 120, and the highest is 60000 |
| STREAM ID | If the sender needs one |
| PASSPHRASE | 10 to 79 characters. A character that is not in ASCII counts as 2 to 4. It must be the same on both sides |

AnyPlay does not save a passphrase or a password. The recent list keeps the URL without them.

## When a stream stops

If no data comes for 5 seconds, AnyPlay adds NO SIGNAL to the [alarm list](alarms.md) and connects again after 1, 2, 4 and then every 8 seconds. When the picture comes back, the entry shows the start and the end of the gap. CLOSE stops the tries.

| Text | Meaning |
| --- | --- |
| CONNECTING | AnyPlay calls the sender or server |
| WAITING FOR SENDER | AnyPlay listens, and no sender has connected |
| NO SIGNAL, NEXT TRY IN n s | The connection failed or stopped |

## Check the connection

The FILE tab shows PROTOCOL, REMOTE ADDRESS and BIT RATE. For SRT it also shows ROUND TRIP, PACKET LOSS and RETRANSMITTED. The tag LOSS on BIT RATE in the fact strip means that SRT lost data in the last 10 seconds.
