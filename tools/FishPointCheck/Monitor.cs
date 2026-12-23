using System;
using System.Collections.Generic;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;

namespace FishPointCheck
{
    internal sealed class Monitor
    {
        internal sealed class Folder
        {
            public string Dir, Label;
            public bool? Found;
            public Folder(string path, string name) { Dir = path; Label = name; }
        }

        sealed class Snapshot
        {
            public long Size, Created, Written;
            public byte[] Bytes;
            public GameLog Log;
            public Decoder Decoder;
            public string Name;
        }

        // Restrict discovery to the game's folders. The report never includes absolute paths.
        readonly List<Folder> folders = new List<Folder>();
        readonly Dictionary<string,Snapshot> seen = new Dictionary<string,Snapshot>(StringComparer.OrdinalIgnoreCase);
        readonly HashSet<string> errors = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        static readonly Regex Exclude = new Regex(@"session|mailbox|cookie|login|token|password|account|credential|steamid|chat|private|auth|profile|^FishPoint-Check", RegexOptions.IgnoreCase);
        static readonly Regex Types = new Regex(@"\.(dat|log|txt|json|xml|csv|db|sqlite|bin|cfg|ini|sav|tmp|bak|cache|data|bytes)$", RegexOptions.IgnoreCase);
        static readonly Regex Mask = new Regex(@"[0-9a-f-]{24,}|\d{9,}|[A-Za-z0-9_-]{40,}|[^\\ ]+@[^\\ ]+", RegexOptions.IgnoreCase);
        static readonly Regex TempName = new Regex(@"^c\d+\.dat$", RegexOptions.IgnoreCase);
        const int M = 1024 * 1024;
        const int MaxCache = 24 * M;
        readonly Report report;
        readonly string selected;
        DateTime nextStatus;
        int cached;
        public bool HasLog, HasFiles;
        public DateTime? LastLogChange { get; private set; }
        public int Updates { get; private set; }

        public static bool IsGameLog(string path)
        {
            try {
                var f = new FileInfo(path);
                if (!f.Exists || !IsPlayerLog(f.Name) || Skipped(f)) return false;
                var prefix = Read(path, 0, (int)Math.Min(CurrentLength(path), 65536));
                string text = Encoding.UTF8.GetString(prefix);
                return text.IndexOf("Product name: RussianFishing4", StringComparison.OrdinalIgnoreCase) >= 0 ||
                       text.IndexOf("RF4.Client.", StringComparison.Ordinal) >= 0;
            } catch (FileReadException) { return false; }
              catch (IOException) { return false; }
              catch (UnauthorizedAccessException) { return false; }
              catch (ArgumentException) { return false; }
        }

        static bool IsPlayerLog(string name)
        {
            return name.Equals("Player.log", StringComparison.OrdinalIgnoreCase) ||
                   name.Equals("output_log.txt", StringComparison.OrdinalIgnoreCase);
        }

        public Monitor(Report report, string user, string appData, string selectedLog = null)
        {
            this.report = report;
            if (selectedLog != null) {
                if (!IsGameLog(selectedLog)) throw new InvalidDataException("Выберите журнал РР4 с именем Player.log или output_log.txt.");
                selected = Path.GetFullPath(selectedLog);
                report.Note("Источник", "Журнал выбран вручную. Соседние файлы не читаются.");
            }
            string low = Path.Combine(user, "AppData", "LocalLow");
            if (selected == null) {
                folders.Add(new Folder(Path.Combine(low, "Russian Fishing LLC", "Russian Fishing 4"), "Журнал"));
                folders.Add(new Folder(Path.Combine(low, "FishSoft LLC", "Russian Fishing 4"), "Журнал FishSoft"));
                folders.Add(new Folder(Path.Combine(low, "RussianFishingLLC", "RussianFishing4Steam"), "Журнал Steam"));
            }
            foreach (string product in new [] { "RussianFishing4Steam", "RussianFishing4" }) {
                string home = Path.Combine(appData, "RussianFishingLLC", product);
                string label = product.EndsWith("Steam") ? "Steam" : "РР4";
                folders.Add(new Folder(home, label));
                foreach (string sub in new [] { "Temp", "Logs", "Cache", "Data" })
                    folders.Add(new Folder(Path.Combine(home, sub), label + "\\" + sub));
            }
        }

        static bool Skipped(FileInfo f)
        {
            return (f.Attributes & (FileAttributes.Directory | FileAttributes.ReparsePoint)) != 0 ||
                   Exclude.IsMatch(f.Name) || !Types.IsMatch(f.Name);
        }

        static string Stamp(long ticks)
        {
            return new DateTime(ticks, DateTimeKind.Utc).ToLocalTime().ToString("yyyy-MM-dd HH:mm:ss.fff");
        }

        public void Scan()
        {
            var found = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            HasLog = false;
            if (selected != null) {
                var file = new FileInfo(selected);
                if (file.Exists && !Skipped(file)) Visit(file, "Выбранный журнал", found);
            }
            foreach (var folder in folders) {
                try {
                    var dir = new DirectoryInfo(folder.Dir);
                    bool present = dir.Exists && (dir.Attributes & FileAttributes.ReparsePoint) == 0;
                    if (present != folder.Found) {
                        if (present || folder.Found == true || folder.Label == "Журнал" || folder.Label == "Steam")
                            report.Note("Папка", folder.Label + (present ? " — найдена" : " — не найдена"), present);
                        folder.Found = present;
                    }
                    if (!present) continue;
                    foreach (var file in dir.GetFiles()) {
                        if (Skipped(file)) continue;
                        if (selected != null && (file.Extension.Equals(".log",StringComparison.OrdinalIgnoreCase)
                                                  || IsPlayerLog(file.Name))) continue;
                        Visit(file, folder.Label, found);
                    }
                } catch (UnauthorizedAccessException) {
                    if (errors.Add(folder.Label)) report.Note("Папка", "Нет доступа к папке " + folder.Label);
                    continue;
                } catch (DirectoryNotFoundException) { continue; }
            }
            foreach (var x in new List<string>(seen.Keys)) {
                if (found.Contains(x)) continue;
                report.Note("Удаление", seen[x].Name + " больше не найден");
                report.Changes++;
                if (seen[x].Bytes != null) cached -= seen[x].Bytes.Length;
                seen.Remove(x);
            }
            HasFiles = found.Count > 0;
            if (report.History) {
                report.Summary("Сводка до начала наблюдения");
                report.History = false;
                report.Note("Старт", "Прочитано событий с предметами: " + report.Items);
                if (!HasLog) report.Note("Ожидание", "Запустите утилиту на ПК с РР4 или укажите Player.log вручную.");
                else report.Note("Журнал", "Архив прочитан. Ожидаю новые записи.");
                nextStatus = DateTime.UtcNow.AddMinutes(1);
            }
            if (DateTime.UtcNow >= nextStatus) {
                report.Note("Проверка", StatusText(), false);
                nextStatus = DateTime.UtcNow.AddMinutes(1);
            }
            report.Flush();
        }

        public string StatusText()
        {
            if (!HasLog) return "Журнал игры не найден";
            if (!LastLogChange.HasValue) return "Журнал найден, новых записей нет";
            return "Журнал обновлён в " + LastLogChange.Value.ToString("HH:mm:ss");
        }

        void Visit(FileInfo file, string label, HashSet<string> found)
        {
            string path = file.FullName;
            if (!found.Add(path)) return;
            string name = label + "\\" + Mask.Replace(file.Name, "<id>");
            try {
                Check(file, name);
                if (IsPlayerLog(file.Name)) HasLog = true;
                if (errors.Remove(name)) report.Note("Доступ", name + " снова доступен");
            } catch (FileReadException) {
                if (errors.Add(name)) report.Note("Доступ", name + " временно недоступен. Повторю чтение.");
            } finally { report.Source = ""; }
        }

        // Use shared reads so the client can append, replace and rename files concurrently.
        sealed class FileReadException : Exception {}
        static long CurrentLength(string path)
        {
            try {
                using (var file = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete))
                    return file.Length;
            } catch (IOException) { throw new FileReadException(); }
              catch (UnauthorizedAccessException) { throw new FileReadException(); }
        }

        static byte[] Read(string path, long offset, int size)
        {
            try {
                using (var file = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete)) {
                    var data = new byte[size];
                    file.Position = offset;
                    int done = 0;
                    while (done < size) {
                        int n = file.Read(data, done, size - done);
                        if (n == 0) throw new FileReadException();
                        done += n;
                    }
                    return data;
                }
            } catch (IOException) { throw new FileReadException(); }
              catch (UnauthorizedAccessException) { throw new FileReadException(); }
        }

        void Check(FileInfo file, string name)
        {
            Snapshot old;
            seen.TryGetValue(file.FullName, out old);
            bool fresh = old == null;
            bool log = file.Extension.Equals(".log", StringComparison.OrdinalIgnoreCase) ||
                       file.Name.Equals("output_log.txt", StringComparison.OrdinalIgnoreCase);
            // Directory listings can be stale for the lifetime of the game's open write handle.
            long length = log || file.Extension.Equals(".dat",StringComparison.OrdinalIgnoreCase) ||
                          file.Extension.Equals(".json",StringComparison.OrdinalIgnoreCase)
                        ? CurrentLength(file.FullName) : file.Length;
            bool reset = fresh || old.Created != file.CreationTimeUtc.Ticks || length < old.Size;
            bool changed = reset || old.Written != file.LastWriteTimeUtc.Ticks || length != old.Size;
            int previous = fresh || old.Bytes == null ? 0 : old.Bytes.Length;
            // Small cache blocks can change without a new modification time or file length.
            bool probe = !log && length <= 2 * M && cached - previous + length <= MaxCache &&
                         (TempName.IsMatch(file.Name) || file.Extension.Equals(".dat", StringComparison.OrdinalIgnoreCase)
                          || file.Extension.Equals(".json", StringComparison.OrdinalIgnoreCase));
            if (!changed && !probe) {
                if (!log || previous == 0) return;
                var tail = Read(file.FullName, length - previous, previous);
                if (System.Linq.Enumerable.SequenceEqual(tail, old.Bytes)) return;
                reset = true;
            }
            var next = new Snapshot { Size = length, Created = file.CreationTimeUtc.Ticks,
                                      Written = file.LastWriteTimeUtc.Ticks, Name = name };
            byte[] data = null;
            int offsetInBuffer = 0;
            string detail = "";
            if (log) {
                // Don't replay the just-rotated log as if it were a new session.
                bool archived = file.Name.Equals("Player-prev.log",StringComparison.OrdinalIgnoreCase);
                if (archived && !report.History) {
                    next.Log = new GameLog(report);
                    next.Decoder = Encoding.UTF8.GetDecoder();
                } else {
                    long start = reset ? 0 : old.Size;
                    int overlap = reset ? 0 : previous;
                    bool cut = length - start > 32 * M;
                    if (cut) { start = length - 32 * M; reset = true; overlap = 0; }
                    data = Read(file.FullName, start - overlap, (int)(length - start) + overlap);
                    for (int j = 0; j < overlap; j++) {
                        if (old.Bytes[j] == data[j]) continue;
                        reset = true;
                        cut = length > 32 * M;
                        int amount = (int)Math.Min(length, 32 * M);
                        data = Read(file.FullName, length-amount, amount);
                        overlap = 0;
                        break;
                    }
                    if (cut) report.Note("Ограничение", name + " — прочитаны последние 32 МБ");
                    next.Log = reset ? new GameLog(report) : old.Log;
                    next.Decoder = reset ? Encoding.UTF8.GetDecoder() : old.Decoder;
                    offsetInBuffer = overlap;
                    int n = Math.Min(96, data.Length);
                    next.Bytes = new byte[n];
                    Array.Copy(data, data.Length - n, next.Bytes, 0, n);
                }
            } else if (probe || (changed && length <= 2*M && file.Extension.Equals(".txt",StringComparison.OrdinalIgnoreCase))) {
                data = Read(file.FullName, 0, (int)length);
                if (probe) next.Bytes = data;
                if (previous != 0 && !reset) {
                    int first = -1, last = -1, different = 0;
                    for (int j = 0; j < Math.Min(previous,data.Length); j++) {
                        if (data[j] == old.Bytes[j]) continue;
                        if (first < 0) first = j;
                        last = j; different++;
                    }
                    if (!changed && different == 0) return;
                    if (different > 0)
                        detail = String.Format(", изменено байтов: {0}, первое и последнее смещения: {1} и {2}", different, first, last);
                }
            }
            string kind = fresh ? (report.History ? "Исходный файл" : "Создан") : reset ? "Перезаписан" : "Изменён";
            string sizes = fresh ? length.ToString() : old.Size + " → " + length;
            report.Note(kind, name + "  " + sizes + " Б" + detail + "  ·  запись " + Stamp(next.Written), !report.History);
            if (!report.History) {
                report.Changes++;
                report.Count("Изменения  " + name);
            }
            if (data != null && log) {
                if (IsPlayerLog(file.Name) && !report.History && !fresh && data.Length > offsetInBuffer) {
                    LastLogChange = DateTime.Now;
                    Updates++;
                }
                string text = new string(Decode(next.Decoder, data, offsetInBuffer));
                next.Log.Feed(text, name, fresh);
            } else if (data != null) {
                report.Source = name + "  ";
                DataFields.ReadFile(file.Name, data, report);
            }
            cached += (next.Bytes == null ? 0 : next.Bytes.Length) - previous;
            seen[file.FullName] = next;
        }

        static char[] Decode(Decoder decoder, byte[] bytes, int start)
        {
            int length = bytes.Length - start;
            var chars = new char[decoder.GetCharCount(bytes, start, length, false)];
            decoder.GetChars(bytes, start, length, chars, 0, false);
            return chars;
        }
    }
}
