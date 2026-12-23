using System;
using System.Collections.Concurrent;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Reflection;
using System.Threading;
using System.Windows.Forms;

[assembly: AssemblyTitle("FishPoint Check")]
[assembly: AssemblyDescription("Диагностика локальных файлов РР4")]
[assembly: AssemblyVersion("1.2.0.0")]

namespace FishPointCheck
{
    internal sealed class MainForm : Form
    {
        static readonly Color Ink = Color.FromArgb(8,23,34), Panel = Color.FromArgb(14,37,52),
            White = Color.FromArgb(232,245,251), Muted = Color.FromArgb(168,196,211),
            Mint = Color.FromArgb(88,223,211), Amber = Color.FromArgb(233,180,76);
        readonly ListBox events = new ListBox();
        readonly Label state, counters, filename, source, signals;
        readonly Button open, stop, select;
        readonly FlowLayoutPanel markers = new FlowLayoutPanel();
        readonly ConcurrentQueue<Tuple<string,DateTime>> marks = new ConcurrentQueue<Tuple<string,DateTime>>();
        readonly AutoResetEvent wake = new AutoResetEvent(false);
        volatile bool stopping;
        bool running, closePending, restart;
        string path, selected;

        [STAThread]
        public static void Main()
        {
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            Application.Run(new MainForm());
        }

        Label Caption(string text, int x, int y, int w, int h, float size, Color color, bool bold = false)
        {
            var c = new Label { Text = text, ForeColor = color, TextAlign = ContentAlignment.MiddleLeft,
                Font = new Font("Segoe UI", size, bold ? FontStyle.Bold : FontStyle.Regular),
                AutoEllipsis = true, UseMnemonic = false };
            c.SetBounds(x,y,w,h);
            Controls.Add(c);
            return c;
        }

        static Button MakeButton(string title, int width, Color back, Color fore)
        {
            var b = new Button { Text = title, Size = new Size(width,36), FlatStyle = FlatStyle.Flat,
                BackColor = back, ForeColor = fore, Cursor = Cursors.Hand, Margin = new Padding(0,0,8,0),
                Font = new Font("Segoe UI",10,FontStyle.Bold), UseVisualStyleBackColor = false };
            b.FlatAppearance.BorderSize = 0;
            return b;
        }

        public MainForm()
        {
            Text = "FishPoint Check 1.2   ·   Диагностика РР4";
            Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
            StartPosition = FormStartPosition.CenterScreen;
            BackColor = Ink;
            AutoScaleDimensions = new SizeF(96,96);
            AutoScaleMode = AutoScaleMode.Dpi;
            ClientSize = new Size(800,565);
            MinimumSize = new Size(816,604);
            Caption("FishPoint   /   Диагностика РР4",22,13,440,40,17,White,true);
            state = Caption("Запуск…",449,15,327,36,11,Mint,true);
            state.TextAlign = ContentAlignment.MiddleRight;
            state.Anchor = AnchorStyles.Top | AnchorStyles.Right;
            counters = Caption("",22,55,756,28,10,Muted);
            source = Caption("",22,84,555,44,10,White);
            source.Anchor = AnchorStyles.Left | AnchorStyles.Top | AnchorStyles.Right;
            select = MakeButton("Выбрать Player.log…",188,Color.FromArgb(25,60,78),White);
            select.Location = new Point(588,88);
            select.Anchor = AnchorStyles.Top | AnchorStyles.Right;
            select.Click += delegate { ChooseLog(); };
            Controls.Add(select);
            signals = Caption("",22,134,754,28,10,Mint,true);
            markers.SetBounds(24,168,754,40);
            Controls.Add(markers);
            foreach (var tag in new [] { "Заброс", "Поклёвка", "Поимка", "В садок", "Отпустил", "Сход", "Кафе", "Водоём", "Продажа" }) {
                int width = tag == "Кафе" || tag == "Сход" ? 60 : tag == "Отпустил" || tag == "Поклёвка" || tag == "Продажа" ? 88 : 77;
                var button = MakeButton(tag, width, Color.FromArgb(25,60,78),White);
                button.Margin = new Padding(0,0,6,0);
                button.Click += delegate { marks.Enqueue(Tuple.Create(button.Text,DateTime.Now)); wake.Set(); };
                markers.Controls.Add(button);
            }
            events.SetBounds(24,225,752,250);
            events.Anchor = AnchorStyles.Left | AnchorStyles.Right | AnchorStyles.Top | AnchorStyles.Bottom;
            events.BorderStyle = BorderStyle.None;
            events.Font = new Font("Consolas",10);
            events.BackColor = Panel;
            events.ForeColor = White;
            events.IntegralHeight = false;
            events.HorizontalScrollbar = true;
            Controls.Add(events);
            filename = Caption("",22,489,403,59,10,Muted);
            filename.Anchor = AnchorStyles.Left | AnchorStyles.Right | AnchorStyles.Bottom;
            open = MakeButton("Показать файл",153,Color.FromArgb(25,60,78),White);
            stop = MakeButton("Завершить",176,Mint,Ink);
            open.Location = new Point(437,500);
            stop.Location = new Point(600,500);
            open.Anchor = stop.Anchor = AnchorStyles.Right | AnchorStyles.Bottom;
            Controls.Add(open);
            Controls.Add(stop);
            open.Click += delegate {
                try { Process.Start("explorer.exe", "/select,\"" + path + "\""); }
                catch (Exception) { MessageBox.Show(this,path,"Путь к отчёту"); }
            };
            stop.Click += delegate { if (running) Finish(); else Begin(); };
            Shown += delegate {
                var args = Environment.GetCommandLineArgs();
                if (args.Length == 2 && Monitor.IsGameLog(args[1])) selected = Path.GetFullPath(args[1]);
                if (args.Length == 2 && args[1]=="--embedded") {
                    var input=new Thread(new ThreadStart(delegate {
                        try { Console.ReadLine(); } catch(IOException) {}
                        try { BeginInvoke(new Action(Close)); } catch(InvalidOperationException) {}
                    }));
                    input.IsBackground=true;
                    input.Start();
                }
                Begin();
            };
            FormClosing += delegate(object sender, FormClosingEventArgs e) {
                if (running) { e.Cancel = true; closePending = true; Finish(); }
            };
        }

        void ChooseLog()
        {
            using (var dialog = new OpenFileDialog {
                Title = "Журнал РР4 для нового отчёта",
                Filter = "Журнал РР4|Player.log;output_log.txt",
                RestoreDirectory = true,
                CheckFileExists = true
            }) {
                string low = Path.Combine(Environment.GetEnvironmentVariable("USERPROFILE"), "AppData", "LocalLow");
                var local = Path.Combine(low, "Russian Fishing LLC", "Russian Fishing 4");
                dialog.InitialDirectory = Directory.Exists(local) ? local : AppDomain.CurrentDomain.BaseDirectory;
                if (dialog.ShowDialog(this) != DialogResult.OK) return;
                if (!Monitor.IsGameLog(dialog.FileName)) {
                    MessageBox.Show(this, "В файле нет признаков журнала РР4. Выберите Player.log или output_log.txt после запуска игры.",
                                    "Журнал РР4", MessageBoxButtons.OK, MessageBoxIcon.Information);
                    return;
                }
                selected = dialog.FileName;
                if (running) { restart = true; Finish(); }
                else Begin();
            }
        }

        void Log(string message)
        {
            if (events.Items.Count >= 300) events.Items.RemoveAt(0);
            events.Items.Add(" " + message);
            events.TopIndex = Math.Max(0,events.Items.Count - events.ClientSize.Height / events.ItemHeight + 1);
        }

        void Begin()
        {
            events.Items.Clear();
            stopping = false;
            running = true;
            state.Text = "Читаю файлы…";
            state.ForeColor = Mint;
            source.Text = selected == null ? "Ищу журнал в папках РР4…" : "Читаю выбранный журнал…";
            filename.Text = "Создание отчёта…";
            counters.Text = "";
            signals.Text = "Сигналы за этот сеанс";
            stop.Text = "Завершить";
            open.Enabled = false;
            select.Enabled = true;
            markers.Enabled = true;
            string input = selected;
            new Thread(new ThreadStart(delegate { Observe(input); })) { Name = "FishPoint Check" }.Start();
        }

        void Finish()
        {
            stopping = true;
            select.Enabled = markers.Enabled = stop.Enabled = false;
            wake.Set();
        }

        void Post(Action callback) { BeginInvoke(callback); }

        Report CreateReport()
        {
            Action<string> display = message => Post(delegate { Log(message); });
            try { return new Report(Environment.GetEnvironmentVariable("FISHPOINT_REPORTS") ?? AppDomain.CurrentDomain.BaseDirectory,display); }
            catch (Exception e) {
                if (!(e is IOException || e is UnauthorizedAccessException)) throw;
                return new Report(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                                  "FishPoint","Reports"),display);
            }
        }

        void Observe(string input)
        {
            string failure = null;
            try {
                using (var report = CreateReport()) {
                    Post(delegate {
                        path = report.FileName;
                        open.Enabled = true;
                        filename.Text = (Path.GetDirectoryName(path) == Path.GetDirectoryName(Application.ExecutablePath)
                            ? "Отчёт рядом с программой" : "Отчёт в папке FishPoint\\Reports") + "\n" + Path.GetFileName(path);
                    });
                    var watcher = new Monitor(report, Environment.GetEnvironmentVariable("USERPROFILE"),
                                               Environment.GetEnvironmentVariable("APPDATA"), input);
                    while (true) {
                        bool last = stopping;
                        watcher.Scan();
                        Tuple<string, DateTime> mark;
                        while (marks.TryDequeue(out mark)) report.Mark(mark.Item1,mark.Item2);
                        string status = watcher.StatusText();
                        bool detected = watcher.HasLog && watcher.Updates > 0;
                        string help = !watcher.HasLog
                            ? "Запустите утилиту на ПК с игрой или выберите её журнал вручную."
                            : (input == null ? "Автопоиск" : "Выбран вручную") + "  ·  " +
                              (detected ? "Обновлений журнала за сеанс: " + watcher.Updates
                               : "Смените снасть в игре. В копии журнала появятся только старые события.");
                        string numbers = String.Format("Действия с предметами  {0}      Предупреждения  {1}      Изменения файлов  {2}      Метки  {3}",
                                                        report.Items,report.Alerts,report.Changes,report.Marks);
                        string counts = String.Format("Возможные поимки за сеанс   {0}      |      Метки вручную     В садок  {1}     Отпустил  {2}     Сход  {3}",
                            report.Candidates, report.Kept, report.Released, report.Lost);
                        Post(delegate {
                            state.Text = status;
                            state.ForeColor = detected ? Mint : Amber;
                            source.Text = help;
                            counters.Text = numbers;
                            signals.Text = counts;
                        });
                        if (last) break;
                        wake.WaitOne(500);
                    }
                    report.Note("Источник", watcher.StatusText() + ". Обновлений журнала за сеанс: " + watcher.Updates);
                    report.Note("Стоп","Проверка завершена. Отчёт сохранён.");
                    report.Summary("Итоги проверки");
                }
            } catch (Exception ex) { failure = "Ошибка при проверке файлов. " + ex.Message; }
            Post(delegate {
                running = false;
                markers.Enabled = false;
                select.Enabled = stop.Enabled = true;
                stop.Text = "Новая проверка";
                state.Text = failure == null ? "Отчёт сохранён" : "Проверка прервана";
                state.ForeColor = Mint;
                source.Text = "Чтобы продолжить наблюдение, начните новую проверку или выберите другой журнал.";
                if (failure != null) {
                    state.ForeColor = Amber;
                    Log(failure);
                    if (!open.Enabled) filename.Text = "Не удалось создать файл отчёта";
                    MessageBox.Show(this,failure,Text,MessageBoxButtons.OK,MessageBoxIcon.Warning);
                }
                if (closePending) Close();
                else if (restart) { restart = false; Begin(); }
            });
        }
    }
}
