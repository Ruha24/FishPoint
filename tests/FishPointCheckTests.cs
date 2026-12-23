// Compile with Events.cs, DataFields.cs and Monitor.cs. No access to installed game files.
using System;
using System.IO;
using System.Text;
using FishPointCheck;

class FishPointCheckTests
{
    static void Check(bool condition, string name)
    {
        if (!condition) throw new Exception(name);
    }

    static void Main()
    {
        string tmp = Directory.CreateDirectory(Path.Combine(Path.GetTempPath(), "FP-check-" + Guid.NewGuid().ToString("N"))).FullName;
        try {
            string home = Path.Combine(tmp, "RussianFishingLLC", "RussianFishing4Steam");
            string dir = Path.Combine(tmp, "AppData", "LocalLow", "Russian Fishing LLC", "Russian Fishing 4");
            string log = Path.Combine(dir, "Player.log");
            string cache = Path.Combine(home, "Temp", "c0001.dat");
            const string id = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";
            const string line = "Context:ItemToHands OUT: " + id + "/feeder_123/True\r\n";
            string filename;
            using (var report = new Report(tmp, delegate(string message) {})) {
                filename = report.FileName;
                var watch = new Monitor(report, tmp, tmp);
                watch.Scan();
                Check(!watch.HasFiles && !watch.HasLog, "Should wait for game");
                Directory.CreateDirectory(dir);
                Directory.CreateDirectory(Path.GetDirectoryName(cache));
                File.WriteAllBytes(cache, new byte[]{1,2,3,4});
                File.WriteAllText(Path.Combine(home, "Session.dat"), "{\"fish\":\"PRIVATE\"}");
                Directory.CreateDirectory(Path.Combine(home, "Mailbox_1"));
                File.WriteAllText(Path.Combine(home,"Mailbox_1","1.dat"), "{\"fish\":\"PRIVATE\"}");
                File.WriteAllText(Path.Combine(home,"Settings.dat"), "{\"appearance\":{\"hud\":{\"showCorf\":true},\"autologin\":true}}");
                File.WriteAllText(log, "login: PRIVATE\r\n" + line.Substring(0,39));
                watch.Scan();
                Check(watch.HasLog && report.Items == 0, "Partial record");
                File.AppendAllText(log, line.Substring(39));
                watch.Scan();
                watch.Scan();
                Check(report.Items == 1, "Complete record once");
                var modified = File.GetLastWriteTimeUtc(cache);
                File.WriteAllBytes(cache, new byte[]{1,2,6,4});
                File.SetLastWriteTimeUtc(cache, modified);
                watch.Scan();
                using (var reader = new StreamReader(new FileStream(filename, FileMode.Open, FileAccess.Read, FileShare.ReadWrite)))
                    Check(reader.ReadToEnd().Contains("изменено байтов: 1"), "Detect same-size cache changes");
                File.WriteAllText(log, "Недостаточно энергии\r\n");
                watch.Scan();
                Check(report.Alerts == 1, "Truncated file");
                File.WriteAllText(log, new string('x', 90) + "\n" + line + "fish=Лещ\n");
                watch.Scan();
                Check(report.Items == 2, "Replacement longer than old file");
                File.Move(log, Path.Combine(dir,"Player-prev.log"));
                File.WriteAllText(log, line.Replace("123","456"));
                watch.Scan();
                Check(report.Items == 3, "Do not duplicate old records on rotation");
                var utf = Encoding.UTF8.GetBytes("Недостаточно энергии\r\n");
                using (var append = new FileStream(log,FileMode.Append,FileAccess.Write,FileShare.ReadWrite)) {
                    append.Write(utf,0,1);
                    append.Flush();
                    watch.Scan();
                    append.Write(utf,1,utf.Length-1);
                    append.Flush();
                    watch.Scan();
                }
                Check(report.Alerts == 2, "Split UTF-8 character");
                File.Delete(cache);
                watch.Scan();
                int n = report.Changes;
                watch.Scan();
                Check(n == report.Changes, "No duplicates on idle poll");
                report.Mark("Поимка", DateTime.Now);
                report.Summary("Итоги проверки");
            }
            string result = File.ReadAllText(filename);
            foreach (var t in new[]{"feeder_456", "showCorf", "Лещ", "Метка вручную", "Итоги проверки", "больше не найден"})
                Check(result.Contains(t), "Missing field: " + t);
            foreach (var t in new[]{"PRIVATE", id, "Session.dat", "Mailbox_", "autologin", tmp})
                Check(!result.Contains(t), "Unexpected private field");
            using (var next = new Report(tmp, delegate(string s) {}))
                Check(next.FileName != filename && File.ReadAllText(filename)==result, "Overwrite");

            // Reproduce running on a machine without RF4, next to a downloaded log.
            string copy = Path.Combine(tmp, "Player.log");
            string empty = Path.Combine(tmp, "empty");
            File.WriteAllText(copy, "foreign application\n");
            Check(!Monitor.IsGameLog(copy), "Reject a log from another game");
            File.WriteAllText(copy, "Product name: RussianFishing4Steam\r\n" + line + "login: PRIVATE\r\n");
            File.WriteAllText(Path.Combine(tmp, "other.log"), line);
            Check(Monitor.IsGameLog(copy), "Recognise RF4");
            using (var manual = new Report(tmp, delegate(string s) {})) {
                var watch = new Monitor(manual, empty, empty, copy);
                watch.Scan();
                watch.Scan();
                Check(watch.HasLog && manual.Items == 1 && watch.Updates == 0 &&
                      !watch.LastLogChange.HasValue, "Archive and adjacent files");
                File.SetLastWriteTimeUtc(copy, DateTime.UtcNow.AddSeconds(-10));
                watch.Scan();
                Check(watch.Updates == 0 && manual.Items == 1, "Metadata alone should not count as new data");
                File.AppendAllText(copy, line);
                watch.Scan();
                Check(manual.Items == 2 && watch.Updates == 1 && watch.LastLogChange.HasValue, "Live update");
                File.Delete(copy);
                watch.Scan();
                Check(!watch.HasLog, "Selected log removed");
            }
            using (var capture = new Report(tmp, delegate(string s) {})) {
                string block = "UsePodsak 00\r\nUnityEngine.DebugLogHandler:Log\r\nUnityEngine.Logger:Log\r\n" +
                    "UnityEngine.Debug:Log\r\nRF4.Client.FishingScene.Test:Check()\r\n" +
                    "RF4.Client.FishingScene.Fisher:Test()\r\nTest:Step()\r\nRF4.Client.Test:";
                block = block.PadRight(656, 'x') + "\r\n\r\n";
                File.WriteAllText(copy, "Product name: RussianFishing4Steam\r\n" + block);
                var watch = new Monitor(capture, empty, empty, copy);
                watch.Scan();
                Check(capture.ArchiveCandidates == 1 && capture.Candidates == 0, "Skip archive for session count");
                File.AppendAllText(copy, block.Substring(0,200));
                watch.Scan();
                Check(capture.Candidates == 0, "Wait for full trace");
                File.AppendAllText(copy, block.Substring(200) + block + block.Replace("\r\n","\n") + block);
                watch.Scan();
                Check(capture.Candidates == 4, "Split or coalesced writes");
                File.AppendAllText(copy, block.Replace("Fisher:", "OtherX:") + block.Replace("Step()", "Steps()") +
                    "UsePodsak 00\r\n\r\n");
                watch.Scan();
                watch.Scan();
                capture.Mark("В садок",DateTime.Now);
                capture.Mark("Отпустил",DateTime.Now);
                capture.Mark("Сход",DateTime.Now);
                Check(capture.Candidates == 4 && capture.Kept == 1 && capture.Released == 1 && capture.Lost == 1,
                      "Other events and manual outcomes do not inflate candidate count");
            }
            Console.WriteLine("FishPoint Check tests passed");
        } finally {
            Directory.Delete(tmp, true);
        }
    }
}
