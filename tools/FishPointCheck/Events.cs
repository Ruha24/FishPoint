using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;

namespace FishPointCheck
{
    internal sealed class Report : IDisposable
    {
        readonly StreamWriter writer;
        readonly Action<string> display;
        readonly SortedDictionary<string,int> totals = new SortedDictionary<string,int>();
        readonly Dictionary<string,int> instances = new Dictionary<string,int>(StringComparer.OrdinalIgnoreCase);
        public string FileName { get; private set; }
        public int Items, Changes, Marks, Alerts;
        public int Candidates, ArchiveCandidates, Kept, Released, Lost;
        public bool History = true;
        public string Source = "";

        public Report(string directory, Action<string> display)
        {
            this.display = display;
            Directory.CreateDirectory(directory);
            string start = DateTime.Now.ToString("yyyy-MM-dd_HH-mm-ss");
            for (int i = 0; ; i++) {
                FileName = Path.Combine(directory, "FishPoint-Check_" + start + (i == 0 ? "" : "_" + i) + ".txt");
                try {
                    writer = new StreamWriter(new FileStream(FileName, FileMode.CreateNew, FileAccess.Write, FileShare.Read),
                                              new UTF8Encoding(true));
                    break;
                } catch (IOException) { if (i >= 100 || !File.Exists(FileName)) throw; }
            }
            writer.WriteLine("FishPoint  /  Диагностика «Русской Рыбалки 4»");
            writer.WriteLine("Начало проверки  " + DateTimeOffset.Now.ToString("yyyy-MM-dd HH:mm:ss zzz"));
            writer.WriteLine("В начале приведены данные, уже имевшиеся на диске. Затем идут события в ходе проверки.");
            writer.WriteLine("Время слева — местное время обнаружения. Время из журнала указано отдельно, где оно есть.");
            writer.WriteLine("ItemToHands — действия с предметом. Значения True/False и подсак не означают поимку.");
            writer.WriteLine("FishPoint Check 1.2. Возможная поимка — экспериментальный признак в журнале. Садок, отпуск и сход отмечаются вручную.");
            writer.WriteLine("Номера экземпляров действуют в пределах отчёта. Параметры AnimDump не имеют расшифровки.");
            writer.WriteLine("Сведения о входе и почта исключены. Названия крафта могут содержать пользовательский текст.");
            writer.Flush();
        }

        public void Note(string kind, string info, bool show = true)
        {
            string stamp = History ? "    архив   " : DateTime.Now.ToString("HH:mm:ss.fff");
            writer.WriteLine("{0}  [{1}]  {2}{3}", stamp, kind, Source, info);
            if (show) display((History ? "История" : stamp.Substring(0,8)) + "   " + info);
        }

        public int Instance(string id)
        {
            int number;
            if (!instances.TryGetValue(id, out number)) instances[id] = number = instances.Count + 1;
            return number;
        }

        public void Count(string what)
        {
            int n;
            string key = (History ? "Архив  " : "Во время работы  ") + what;
            totals.TryGetValue(key, out n);
            totals[key] = n + 1;
        }

        public void Mark(string title, DateTime when)
        {
            Marks++;
            if (title == "В садок") Kept++;
            if (title == "Отпустил") Released++;
            if (title == "Сход") Lost++;
            Note("Метка вручную", title + "  ·  нажатие в " + when.ToString("HH:mm:ss.fff"));
            Count("Метка  " + title);
            Flush();
        }

        public void Summary(string header)
        {
            writer.WriteLine();
            writer.WriteLine("────  " + header + "  ────");
            writer.WriteLine("Записей ItemToHands OUT: {0}. Экземпляров предметов: {1}. Предупреждений: {2}. Изменений файлов: {3}. Меток: {4}.",
                             Items, instances.Count, Alerts, Changes, Marks);
            writer.WriteLine("Сигналов возможной поимки за сеанс: {0}. В архиве: {1}. Вручную отмечено в садок: {2}, отпущено: {3}, сходов: {4}.",
                             Candidates, ArchiveCandidates, Kept, Released, Lost);
            foreach (var t in totals) writer.WriteLine("{0,6}  {1}", t.Value, t.Key);
            writer.WriteLine();
            Flush();
        }

        public void Flush() { writer.Flush(); }
        public void Dispose() { writer.Dispose(); }
    }

    // Only recognised fields are emitted. Never copy free-form log lines into a report.
    internal sealed class GameLog
    {
        const string GuidFormat = @"([0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12})";
        static readonly Regex Item = new Regex(@"^Context:ItemToHands (IN|OUT): " + GuidFormat +
            @"/([a-z0-9_.-]{1,100})(?:/(True|False))?$", RegexOptions.IgnoreCase);
        static readonly Regex Step = new Regex("^" + GuidFormat + @": (ToHands(?:L|Item)\d+)$", RegexOptions.IgnoreCase);
        static readonly Regex Stamp = new Regex(@"^(\d{4}\.\d\d\.\d\d \d\d:\d\d:\d\d\.\d{3}[+-]\d\d:\d\d) (.*)$");
        static readonly Regex State = new Regex(@"^\[(\d+)\] (-?\d+)(?:: (True|False|-?[\d,.-]+))?$");
        static readonly Regex Net = new Regex(@"^(UsePodsak|UpdatePodsakHandState|_removePodsakFromHands) (\d+)$");
        static readonly Regex Screen = new Regex(@"^DISPLAY .*?/ w (\d+) / h (\d+)");
        static readonly Regex Engine = new Regex(@"^Initialize engine version: ([\w.]+)");
        static readonly Regex Product = new Regex(@"^Product name: (RussianFishing4\w*)$");
        static readonly Regex Disconnect = new Regex(@"^Game server disconnected: (\d+)");
        static readonly string[] Notices = {
            "Рыбак сыт и не нуждается в пище", "Недостаточно энергии",
            "В этом месте невозможно установить подставку под удилище",
            "Одновременно можно использовать не более трех удилищ предназначенных для ловли",
            "Удилище установлено слишком далеко"
        };
        readonly Report report;
        string pending = "";
        bool tooLong;
        long line;
        bool dump;
        readonly StringBuilder parameters = new StringBuilder();
        readonly NetTrace net = new NetTrace();
        bool netHistory, partialHistory;
        string recentItem;
        long netStart;

        public GameLog(Report report) { this.report = report; }

        public void Feed(string text, string name, bool initialRead = false)
        {
            int pos = 0;
            bool history = report.History || initialRead;
            while (pos < text.Length) {
                int end = text.IndexOf('\n', pos);
                int length = (end < 0 ? text.Length : end) - pos;
                if (pending.Length == 0 && !tooLong) partialHistory = history;
                if (length + pending.Length > 8192) tooLong = true;
                if (!tooLong) pending += text.Substring(pos, length);
                if (end < 0) break;
                line++;
                if (!tooLong) {
                    report.Source = name + " · " + line + "  ";
                    string value = pending.TrimEnd('\r').TrimStart('\uFEFF');
                    TrackNet(value, name, partialHistory);
                    if (value.Length > 0) Parse(value);
                } else net.Reset();
                pending = "";
                tooLong = false;
                pos = end + 1;
            }
            report.Source = "";
        }

        // A 9-line block (660 bytes with CRLF) preceded all four reported fish
        // in one annotated session. Count complete blocks, not disk writes.
        void TrackNet(string value, string name, bool history)
        {
            if (value == "UsePodsak 00") {
                netStart = line;
                netHistory = history;
            }
            if (!net.Feed(value)) return;
            report.Source = name + " · " + netStart + "  ";
            if (net.Candidate) {
                if (netHistory) report.ArchiveCandidates++; else report.Candidates++;
                string item = recentItem == null ? "" : "  ·  последний предмет " + recentItem;
                report.Note(netHistory ? "Сигнал в архиве" : "Сигнал за сеанс",
                    "Возможная поимка №" + (netHistory ? report.ArchiveCandidates : report.Candidates) + item, !netHistory);
            }
            if (!netHistory) report.Note("Блок UsePodsak", net.Lines + " строк, " + net.Bytes + " Б с CRLF", false);
        }

        void Parse(string text)
        {
            if (text.Length == 0) return;
            Match m;
            if (dump && text[0] == '[' && (m = State.Match(text)).Success) {
                if (parameters.Length < 2500)
                    parameters.Append(m.Groups[1].Value).Append('=').Append(m.Groups[3].Success ? m.Groups[3].Value : m.Groups[2].Value).Append(' ');
                return;
            }
            if (text == "State:" || text == "Params:") {
                if (dump && text == "Params:") parameters.Append("| параметры ");
                return;
            }
            if (dump) {
                if (parameters.Length > 0) report.Note("AnimDump", "Состояние " + parameters.ToString().Trim(), false);
                parameters.Clear();
                dump = false;
            }
            if (text.StartsWith("Context:ItemToHands", StringComparison.Ordinal)) {
                if (!(m = Item.Match(text)).Success) return;
                string dir = m.Groups[1].Value, code = m.Groups[3].Value;
                int n = report.Instance(m.Groups[2].Value);
                string thing = code + "  №" + n;
                string result = m.Groups[4].Value;
                report.Note("ItemToHands " + dir, thing + "  " + dir + " " + result, !report.History && dir == "OUT");
                if (dir == "OUT") {
                    if (result == "True") recentItem = thing;
                    report.Items++;
                    report.Count("Предмет  " + thing + "  " + result);
                }
                dump = true;
                return;
            }
            if (text.StartsWith("RF4.Client.FishingScene.Fish:FixedUpdate(", StringComparison.Ordinal)) {
                report.Count("Fish:FixedUpdate в стеке вызовов");
                return;
            }
            if (text.StartsWith("Unity", StringComparison.Ordinal) || text.StartsWith("RF4.", StringComparison.Ordinal)
                || text.StartsWith("  at ", StringComparison.Ordinal)) return;
            if ((m = Step.Match(text)).Success) {
                report.Note("Анимация", "Предмет №" + report.Instance(m.Groups[1].Value) + "  " + m.Groups[2].Value, false);
                return;
            }
            if ((m = Net.Match(text)).Success) {
                report.Note("Подсак", text, false);
                report.Count("Подсак  " + text);
                return;
            }
            if ((m = Stamp.Match(text)).Success) {
                report.Source += m.Groups[1].Value + "  ";
                text = m.Groups[2].Value;
            }
            if ((m = Engine.Match(text)).Success) { report.Note("Клиент", "Unity " + m.Groups[1].Value, false); return; }
            if ((m = Product.Match(text)).Success) { report.Note("Клиент", m.Groups[1].Value, false); return; }
            if ((m = Screen.Match(text)).Success) { report.Note("Экран", m.Groups[1].Value + " × " + m.Groups[2].Value, false); return; }
            string alert = null;
            if ((m = Disconnect.Match(text)).Success) alert = "Отключение от сервера, код " + m.Groups[1].Value;
            else if (text.StartsWith("System.TimeoutException:")) alert = "Истекло время ожидания ответа";
            else if (text.StartsWith("Game server FAILED:") || text.StartsWith("Game bootstrapping failed:")) alert = "Ошибка запуска или подключения";
            else if (text == "Shutdown TerminateApp") alert = "Клиент завершает работу";
            else if (text.StartsWith("Vector3.GetNormalized source vector is ZERO")) alert = "Предупреждение Vector3";
            else if (Array.IndexOf(Notices, text) >= 0) alert = text;
            if (alert != null) {
                report.Alerts++;
                report.Note("Игра", alert, !report.History);
                report.Count(alert);
                return;
            }
            DataFields.ReadLine(text, report);
        }
    }
}
