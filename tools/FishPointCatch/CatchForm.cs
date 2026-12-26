using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Diagnostics;
using System.IO;
using System.Globalization;
using System.Linq;
using System.Reflection;
using System.Threading.Tasks;
using System.Windows.Forms;

[assembly: AssemblyTitle("FishPoint Catch")]
[assembly: AssemblyDescription("Журнал улова РР4 с локальным распознаванием")]
[assembly: AssemblyVersion("1.3.0.0")]

namespace FishPointCatch
{
    internal sealed partial class CatchForm : Form
    {
        public static readonly Color Bg=Color.FromArgb(8,23,34), White=Color.FromArgb(232,245,251),
           Mint=Color.FromArgb(88,223,211), Amber=Color.FromArgb(233,180,76), Muted=Color.FromArgb(168,196,211),
           Blue=Color.FromArgb(25,60,78);
        readonly Label status, summary, title, mode, location, selected, bait;
        readonly Button pick, preview, reset, pause, open, edit;
        readonly CheckBox automatic=new CheckBox();
        readonly ListBox recent=new ListBox();
        readonly Timer poll=new Timer { Interval=110 };
        readonly string settings=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"FishPoint","Catch");
        readonly Func<RectangleF,Bitmap> grab;
        readonly RodTracker rods=new RodTracker();
        readonly GearMemory equipment=new GearMemory();
        readonly QuickBait quick=new QuickBait();
        readonly WaterTracker water;
        readonly PassCard pass=new PassCard();
        DateTime nextPass;
        DateTime nextWater;
        string signalWater="", signalWaterSource="";
        readonly Timer pointer=new Timer { Interval=22 };
        bool mouseDown,mouseVisible;
        Reader gearReader;
        Gear signalGear;
        DateTime nextGear;
        DateTime fastGearUntil, nextPrune, nextCleanup=DateTime.UtcNow.AddDays(1);
        int gearSession,gearTicket;
        bool scanningGear;
        Rod signalRod;
        LogTail tail;
        Reader reader;
        Journal output;
        RectangleF region;
        int signals, accepted, totalWeight, serial, checks;
        bool paused, busy, manual, closing, failed;
        DateTime trigger;
        DateTime lastSearch;
        string lastError="";
        Votes votes;

        [STAThread]
        public static void Main()
        {
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            var args=Environment.GetCommandLineArgs();
            // Offline replay of a saved log must not read the live game window.
            string replay=Environment.GetEnvironmentVariable("FISHPOINT_TEST_LOG");
            if(!string.IsNullOrEmpty(replay) && Environment.GetEnvironmentVariable("FISHPOINT_OFFLINE")=="1") {
                if(LogTail.Valid(replay)) Application.Run(new CatchForm(_=>null,replay));
                return;
            }
            Application.Run(new CatchForm(ScreenGrab.Game,args.Length==2 ? args[1] : null));
        }

        public static Label Caption(string text,float size,Color color,bool bold=false)
        {
            return new Label { ForeColor=color,Text=text,UseMnemonic=false,AutoEllipsis=true,
                Font=new Font("Segoe UI",size,bold?FontStyle.Bold:FontStyle.Regular),TextAlign=ContentAlignment.MiddleLeft };
        }
        public static Button ButtonOf(string text,int w,bool strong=false)
        {
            var b=new Button {Text=text,Font=new Font("Segoe UI",10,FontStyle.Bold), FlatStyle=FlatStyle.Flat,
                Size=new Size(w,38), BackColor=strong?Mint:Blue, ForeColor=strong?Bg:White,
                Cursor=Cursors.Hand,UseVisualStyleBackColor=false };
            b.FlatAppearance.BorderSize=0;
            return b;
        }

        public CatchForm(Func<RectangleF,Bitmap> capture,string initialLog)
        {
            grab=capture;
            water=new WaterTracker(embedded ? embeddedFolder : null);
            water.SetLogOnly(Environment.GetEnvironmentVariable("FISHPOINT_WATER_LOG_ONLY")=="1");
            Text="FishPoint Catch 1.3   ·   Журнал улова";
            Icon=Icon.ExtractAssociatedIcon(Application.ExecutablePath);
            StartPosition=FormStartPosition.CenterScreen;
            BackColor=Bg;
            AutoScaleDimensions=new SizeF(96,96);
            AutoScaleMode=AutoScaleMode.Dpi;
            ClientSize=new Size(832,602);
            MinimumSize=new Size(848,641);
            var brand=Caption("FishPoint   /   Журнал улова",17,White,true);
            brand.SetBounds(22,12,395,42);
            status=Caption("Запуск…",11,Amber,true);
            status.SetBounds(422,14,386,38);
            status.TextAlign=ContentAlignment.MiddleRight;
            status.Anchor=AnchorStyles.Top|AnchorStyles.Right;
            summary=Caption("",11,Mint,true);
            summary.SetBounds(23,58,785,33);
            title=Caption("",10,Muted);
            title.SetBounds(23,92,785,29);
            mode=Caption("",10,White);
            mode.SetBounds(23,124,785,30);
            pick=ButtonOf("Выбрать Player.log",184);
            preview=ButtonOf("Снимок и область",181);
            reset=ButtonOf("Всё окно игры",155);
            pause=ButtonOf("Пауза",140,true);
            pick.Location=new Point(24,166);
            preview.Location=new Point(218,166);
            reset.Location=new Point(409,166);
            pause.Location=new Point(668,166);
            pause.Anchor=AnchorStyles.Top|AnchorStyles.Right;
            var hint=Caption("Смените наживку в игре. Карточку улова оставьте на 3–4 с.",10,Muted);
            hint.SetBounds(23,214,451,32);
            selected=Caption("",10,Mint,true);
            selected.SetBounds(478,214,330,32);
            selected.TextAlign=ContentAlignment.MiddleRight;
            selected.Anchor=AnchorStyles.Top|AnchorStyles.Right;
            automatic.Text="Авточтение снасти";
            automatic.Checked=true;
            automatic.ForeColor=White;
            automatic.Font=new Font("Segoe UI",10,FontStyle.Bold);
            automatic.SetBounds(24,259,180,35);
            automatic.CheckedChanged+=delegate {
                quick.Reset();
                gearTicket++;
                equipment.ForgetFrame();
                if(!automatic.Checked) equipment.ClearAutomatic();
                DisplayGear();
            };
            bait=Caption("",10,Mint);
            bait.SetBounds(210,257,428,40);
            bait.Anchor=AnchorStyles.Left|AnchorStyles.Right|AnchorStyles.Top;
            edit=ButtonOf("Снасть вручную",164);
            edit.Location=new Point(644,258);
            edit.Anchor=AnchorStyles.Top|AnchorStyles.Right;
            edit.Enabled=false;
            edit.Click+=delegate { EditGear(); };
            recent.SetBounds(24,315,784,205);
            recent.Anchor=AnchorStyles.Left|AnchorStyles.Right|AnchorStyles.Top|AnchorStyles.Bottom;
            recent.BorderStyle=BorderStyle.None;
            recent.IntegralHeight=false;
            recent.HorizontalScrollbar=true;
            recent.Font=new Font("Segoe UI",11);
            recent.BackColor=Color.FromArgb(14,37,52);
            recent.ForeColor=White;
            location=Caption("Создание файла…",10,Muted);
            location.SetBounds(23,534,589,50);
            location.Anchor=AnchorStyles.Left|AnchorStyles.Right|AnchorStyles.Bottom;
            open=ButtonOf("Показать CSV",171);
            open.Location=new Point(637,541);
            open.Anchor=AnchorStyles.Right|AnchorStyles.Bottom;
            Controls.AddRange(new Control[]{brand,status,summary,title,mode,pick,preview,reset,pause,hint,selected,automatic,bait,edit,recent,location,open});
            if(embedded) { ShowInTaskbar=false; Opacity=0; }
            Shown+=delegate {
                if(embedded) { Hide(); Opacity=1; ConnectParent(); }
                Start(initialLog);
                if(embedded) Publish();
            };
            pick.Click+=delegate { PickFile(); };
            preview.Click+=delegate { Preview(); };
            reset.Click+=delegate { SetRegion(RectangleF.Empty); };
            pause.Click+=delegate { TogglePause(); };
            open.Click+=delegate {
                try { Process.Start("explorer.exe","/select,\""+output.PathName+"\""); }
                catch(Exception) { MessageBox.Show(this,output.PathName,"Журнал улова"); }
            };
            poll.Tick+=delegate { Poll(); };
            pointer.Tick+=delegate { TrackPointer(); };
            FormClosing+=delegate(object sender,FormClosingEventArgs e) {
                if(embedded && !exitRequested && e.CloseReason==CloseReason.UserClosing) {
                    e.Cancel=true; Hide(); return;
                }
                pointer.Dispose();
                closing=true; poll.Stop();
                if(busy) Complete("Закрыто до завершения");
                if(output!=null) output.Dispose();
            };
        }

        void TogglePause()
        {
            paused=!paused;
            pause.Text=paused?"Продолжить":"Пауза";
            if(paused) {
                quick.Reset();
                pass.Confirm(null,DateTime.UtcNow);
                if(busy) Complete("Остановлено");
                gearTicket++;
                equipment.Clear();
                DisplayGear();
                selected.Text="";
                SetStatus("На паузе");
            } else Attach(manual?tail.FileName:LogTail.Auto(),manual);
        }

        void Start(string initialLog)
        {
            try {
                LoadRegion();
                UpdateCounts();
                reader=new Reader();
                try { output=new Journal(embedded ? embeddedFolder : AppDomain.CurrentDomain.BaseDirectory); }
                catch(Exception e) {
                    if(embedded) throw;
                    if(!(e is UnauthorizedAccessException || e is IOException)) throw;
                    output=new Journal(settings);
                }
                location.Text="Автосохранение в CSV   ·   вес в граммах\n"+output.PathName;
                if(initialLog!=null && LogTail.Valid(initialLog)) Attach(Path.GetFullPath(initialLog),true);
                else Attach(LogTail.Auto(),false);
                poll.Start();
                pointer.Start();
            } catch(Exception ex) {
                failed=true;
                automatic.Enabled=open.Enabled=pick.Enabled=pause.Enabled=preview.Enabled=reset.Enabled=false;
                SetStatus("Не удалось начать запись");
                location.Text=ex.Message;
                Log("Проверьте русский компонент OCR в параметрах языка Windows.");
                if(!embedded) MessageBox.Show(this,ex.Message,"FishPoint Catch",MessageBoxButtons.OK,MessageBoxIcon.Warning);
            }
        }

        void SetStatus(string state,bool ok=false)
        {
            status.ForeColor=ok?Mint:Amber;
            status.Text=state;
        }
        void Log(string text)
        {
            if(recent.Items.Count>=250) recent.Items.RemoveAt(0);
            recent.Items.Add("  "+DateTime.Now.ToString("HH:mm:ss")+"     "+text);
            recent.TopIndex=Math.Max(0,recent.Items.Count-recent.ClientSize.Height/recent.ItemHeight+1);
        }
        void UpdateCounts()
        {
            summary.Text=String.Format("Сигналов   {0}       Распознано   {1}       Для проверки   {2}       Общий вес распознанных   {3} г",
                                          signals,accepted,checks,totalWeight);
        }

        void LoadRegion()
        {
            string file=Path.Combine(settings,"region.txt");
            try {
                if(File.Exists(file)) {
                    var q=File.ReadAllText(file).Split(';').Select(s=>float.Parse(s,CultureInfo.InvariantCulture)).ToArray();
                    if(q.Length==4 && q[0]>=0 && q[1]>=0 && q[2]>0 && q[3]>0 && q[0]+q[2]<=1.00001 && q[1]+q[3]<=1.00001)
                        region=new RectangleF(q[0],q[1],q[2],q[3]);
                }
            } catch(Exception) { Log("Не удалось прочитать область. Использую всё окно."); }
            DescribeRegion();
        }
        void DescribeRegion()
        {
            mode.Text=(region.IsEmpty?"Улов по сигналу":"Область улова "+region.Width.ToString("P0")+" × "+region.Height.ToString("P0"))+
                "   ·   Снасть читается из активного окна РР4   ·   Без сохранения снимков";
        }
        void SetRegion(RectangleF box)
        {
            region=box;
            DescribeRegion();
            try {
                Directory.CreateDirectory(settings);
                File.WriteAllText(Path.Combine(settings,"region.txt"),string.Join(";",new[]{box.X,box.Y,box.Width,box.Height}
                    .Select(x=>x.ToString("R",CultureInfo.InvariantCulture))));
            } catch(Exception) { Log("Область действует до закрытия программы."); }
        }

        void Attach(string path,bool chosen)
        {
            water.Reset();
            nextWater=DateTime.MinValue;
            quick.Reset();
            gearTicket++;
            equipment.Clear();
            bait.Text="";
            edit.Enabled=false;
            manual=chosen;
            selected.Text="";
            tail=path==null ? null : new LogTail(path,rods,water);
            lastSearch=DateTime.UtcNow;
            title.Text=path??"Запустите РР4 на этом компьютере или укажите текущий Player.log.";
            lastError="";
            SetStatus(paused?"На паузе":"Ищу журнал РР4…");
            if(!paused) Poll();
        }

        void PickFile()
        {
            using(var dlg=new OpenFileDialog { Filter="Журнал РР4|Player.log;output_log.txt|Журналы|*.log",RestoreDirectory=true,
                Title="Выберите журнал, который обновляет игра" }) {
                if(dlg.ShowDialog(this)!=DialogResult.OK) return;
                if(!LogTail.Valid(dlg.FileName)) { Log("Файл не похож на журнал РР4. Проверьте путь."); return; }
                Attach(dlg.FileName,true);
            }
        }

        void Preview()
        {
            poll.Stop();
            gearTicket++;
            try {
                using(var dlg=new OpenFileDialog { Filter="Снимок окна игры|*.png;*.jpg;*.jpeg;*.bmp",RestoreDirectory=true,
                    Title="Выберите снимок всего окна игры с карточкой улова" }) {
                    if(dlg.ShowDialog(this)!=DialogResult.OK) return;
                    using(var image=new Bitmap(dlg.FileName))
                    using(var viewer=new RegionForm(image,region,reader)) {
                        if(viewer.ShowDialog(this)==DialogResult.OK) SetRegion(viewer.RegionBox);
                    }
                }
            } catch(Exception ex) { Log("Не удалось открыть снимок. "+ex.Message); }
            finally {
                if(!closing && !failed) { Attach(manual?tail.FileName:LogTail.Auto(),manual); poll.Start(); }
            }
        }

        void DisplayGear()
        {
            Rod rod=rods.Current;
            edit.Enabled=!paused && !failed && !busy && rod!=Rod.Unknown;
            var g=equipment.Get(rod);
            if(paused) bait.Text="";
            else if(rod==Rod.Unknown) bait.Text="Возьмите удилище в руки.";
            else if(g==null) bait.Text=automatic.Checked ? "Жду выбор наживки или приманки в игре." : "Авточтение выключено";
            else bait.Text=(g.Manual ? "Вручную" : g.BaitSource==QuickBait.MenuSource ? "Меню" : "OCR")+
                "  ·  "+g.Updated.ToString("HH:mm:ss")+"  ·  "+g.Summary;
        }

        void EditGear()
        {
            var rod=rods.Current;
            if(rod==Rod.Unknown || busy || paused) return;
            int session=rods.Session;
            quick.Reset();
            gearTicket++;
            using(var dialog=new GearForm(rod,equipment.Get(rod))) {
                if(dialog.ShowDialog(this)!=DialogResult.OK || session!=rods.Session) return;
                gearTicket++;
                equipment.Set(rod,dialog.Value);
                Log(rod.Caption+"   ·   "+(dialog.Value==null ? "Снасть сброшена" : dialog.Value.Summary+"   ·   Вручную"));
                DisplayGear();
            }
        }

        void TrackPointer()
        {
            if(!automatic.Checked || closing || failed || paused || busy || !Enabled || !poll.Enabled ||
               rods.Current==Rod.Unknown || lastError!="") return;
            var saved=equipment.Get(rods.Current);
            if(saved!=null && saved.Manual) return;
            Point pos;
            bool visible=ScreenGrab.Pointer(out pos);
            if(visible && !mouseVisible) nextGear=DateTime.MinValue;
            mouseVisible=visible;
            bool down=visible && (Control.MouseButtons & MouseButtons.Left)!=0;
            if(down && !mouseDown) {
                quick.Click(pos,DateTime.Now);
                nextGear=DateTime.MinValue;
            }
            mouseDown=down;
        }

        async void CheckGear()
        {
            if(passScan!=null || scanningGear || busy || !Enabled) return;
            var now=DateTime.UtcNow;
            var rod=rods.Current;
            var known=equipment.Get(rod);
            bool gear=automatic.Checked && tail!=null && rod!=Rod.Unknown && (known==null || !known.Manual);
            bool locate=embedded && water.ReadScreen;
            bool scanPass=embedded && automatic.Checked;
            bool recover=scanPass && tail!=null && tail.EarlierPoles>0;
            if((!gear || now<nextGear) && (!locate || now<nextWater) && (!scanPass || now<nextPass)) return;
            if(scanPass) nextPass=now.AddMilliseconds(1200);
            // Share the same OCR pass with the tackle reader, including before a rod is selected.
            if(gear) nextGear=now.AddMilliseconds(mouseVisible || quick.Active || now<fastGearUntil ? 230 : 690);
            if(locate) nextWater=now.AddMilliseconds(water.Arriving || water.Pending ? 300 : 1800);
            bool arriving=water.Arriving;
            bool located=water.Slug!="";
            int ticket=gearTicket;
            scanningGear=true;
            try {
                using(var bmp=grab(RectangleF.Empty)) {
                    if(bmp==null) { equipment.ForgetFrame(); quick.Reset(); water.Observe("",now); pass.Confirm(null,now); return; }
                    var seen=DateTime.Now;
                    if(gearReader==null) gearReader=new Reader();
                    string passMessage=null;
                    bool passOpen=false;
                    var result=await Task.Run(()=>{
                        var rows=gearReader.ReadRows(bmp);
                        if(scanPass) passMessage=PassOverview.Read(rows,bmp,gearReader);
                        passOpen=passMessage!=null || PassCard.Visible(rows);
                        if(passOpen) {
                            if(scanPass && passMessage==null) passMessage=PassCard.Read(rows,bmp,gearReader);
                            return Tuple.Create<Gear,BaitFrame,bool,string>(null,null,false,"");
                        }
                        if(recover && (passMessage=Keepnet.Read(rows,bmp,gearReader))!=null) {
                            passOpen=true;
                            return Tuple.Create<Gear,BaitFrame,bool,string>(null,null,false,"");
                        }
                        var place=locate ? WaterTracker.Detect(rows,bmp.Width,bmp.Height,arriving,located) : "";
                        var frame=gear ? new BaitFrame(rows,seen) : null;
                        return Tuple.Create(gear ? GearReader.ReadSetup(rows,rod,seen,bmp,gearReader) : null,frame,
                            gear && frame.VerifyNotice(bmp,gearReader),place);
                    });
                    if(closing || failed || ticket!=gearTicket || busy || paused || rods.Current!=rod) return;
                    var update=pass.Confirm(passMessage,now);
                    if(passOpen) {
                        quick.Reset();
                        equipment.ForgetFrame();
                        water.Observe("",now);
                        if(update!=null && !exitRequested) channel.WriteLine(update);
                        nextPass=DateTime.UtcNow.AddMilliseconds(scanPass?450:1200);
                        nextGear=nextWater=nextPass;
                        return;
                    }
                    if(locate) {
                        if(water.Observe(result.Item4,now)) {
                            Log("Водоём   ·   "+WaterTracker.Name(water.Slug));
                            Publish();
                        }
                        if(water.Pending) nextWater=now.AddMilliseconds(250);
                    }
                    if(!gear) return;
                    var g=result.Item1;
                    if(g!=null) {
                        quick.Reset();
                        // Короткое окно оснастки: успеть подтвердить все поля вторым чтением.
                        if(known==null || known.Bait!=g.Bait || (g.Line!="" && known.Line!=g.Line))
                            fastGearUntil=DateTime.UtcNow.AddSeconds(3);
                    }
                    else if(quick.Feed(result.Item2,rod,equipment,result.Item3)) {
                        fastGearUntil=DateTime.UtcNow.AddSeconds(4);
                        var choice=equipment.Get(rod);
                        Log(rod.Caption+"   ·   "+choice.Summary+"   ·   "+choice.BaitSource);
                    }
                    if((quick.Active || DateTime.UtcNow<fastGearUntil) && nextGear>DateTime.UtcNow.AddMilliseconds(170))
                        nextGear=DateTime.UtcNow.AddMilliseconds(170);
                    if(equipment.Observe(rod,g)) Log(rod.Caption+"   ·   "+g.Summary+"   ·   Окно снасти");
                    DisplayGear();
                }
            } catch(Exception) {
                if(!closing && ticket==gearTicket) {
                    quick.Reset();
                    equipment.ForgetFrame();
                    Log("Не удалось прочитать экран. Повтор через 10 секунд.");
                    nextPass=nextWater=nextGear=DateTime.UtcNow.AddSeconds(10);
                }
            } finally { scanningGear=false; }
        }

        void Poll()
        {
            if(passScan!=null) CheckPassScan();
            if(DateTime.UtcNow>=nextPrune) {
                nextPrune=DateTime.UtcNow.AddMinutes(1);
                equipment.Expire(DateTime.Now);
                if(DateTime.UtcNow>=nextCleanup) {
                    nextCleanup=DateTime.UtcNow.AddDays(1);
                    quick.Reset();
                    if(reader!=null) reader.ReleaseBuffer();
                    if(gearReader!=null) gearReader.ReleaseBuffer();
                    recent.Items.Clear();
                }
            }
            if(paused || failed || closing) return;
            try {
                if(!manual && (DateTime.UtcNow-lastSearch).TotalSeconds>3) {
                    lastSearch=DateTime.UtcNow;
                    var file=LogTail.Auto();
                    if(file!=null && (tail==null || !tail.FileName.Equals(file,StringComparison.OrdinalIgnoreCase))) {
                        if(tail!=null) {
                            water.Reset();
                            nextWater=DateTime.MinValue;
                            gearTicket++;
                        }
                        tail=new LogTail(file,rods,water);
                        title.Text=file;
                    }
                }
                if(tail==null) { SetStatus("Журнал РР4 не найден"); CheckGear(); return; }
                bool initial=!tail.Ready;
                int snapshot=tail.Snapshot;
                int scene=tail.Scene;
                Rod before=rods.Current;
                var hits=tail.Poll();
                if(scene!=tail.Scene) {
                    nextWater=DateTime.MinValue;
                    gearTicket++;
                    if(water.Auto && water.Slug!="") Log("Водоём   ·   "+WaterTracker.Name(water.Slug)+"   ·   "+water.Source);
                    if(embedded && !initial) Publish();
                }
                if(gearSession!=rods.Session) {
                    quick.Reset();
                    gearSession=rods.Session;
                    gearTicket++;
                    equipment.Clear();
                }
                if(before!=rods.Current) { gearTicket++; equipment.ForgetFrame(); quick.Reset(); nextGear=DateTime.MinValue; }
                selected.Text=rods.Current==Rod.Unknown ? "Удилище не определено" : "По логу   ·   "+rods.Current.Caption;
                if(snapshot!=tail.Snapshot) {
                    Log("Журнал подключён. Сигналов до подключения · "+tail.Earlier);
                    if(embedded && !exitRequested) {
                        channel.WriteLine("history\t"+tail.Earlier+"\t"+tail.EarlierPoles);
                        if(tail.Visits.Count>0) channel.WriteLine("visits\t"+string.Join("\t",tail.Visits));
                    }
                }
                if(hits.Count==0 && !busy) SetStatus("Жду сигнал поимки",true);
                lastError="";
                for(int i=0;i<hits.Count && !failed;i++) {
                    if(busy) Complete("Следующий сигнал");
                    if(failed) break;
                    signals++; trigger=DateTime.Now;
                    signalWater=hits[i].Water;
                    signalWaterSource=hits[i].Source;
                    signalRod=hits[i].Rod;
                    signalGear=equipment.Get(signalRod);
                    quick.Reset();
                    gearTicket++;
                    equipment.ForgetFrame();
                    votes=new Votes(); busy=true;
                    pick.Enabled=preview.Enabled=reset.Enabled=false;
                    SetStatus("Читаю карточку улова…",true);
                    UpdateCounts();
                    if(i+1<hits.Count) Complete("Несколько сигналов одновременно");
                    else Scan(++serial);
                }
                DisplayGear();
                if(!failed) CheckGear();
            } catch(Exception ex) {
                quick.Reset();
                selected.Text="";
                edit.Enabled=false;
                bait.Text="";
                SetStatus("Журнал недоступен");
                if(lastError!=ex.GetType().Name) Log("Ожидаю доступ к журналу игры.");
                lastError=ex.GetType().Name;
            }
        }

        async void Scan(int ticket)
        {
            var clock=Stopwatch.StartNew();
            int frames=0,errors=0;
            foreach(int target in new[]{140,510,900,1410,2000,2700,3500,4500,5700,7100}) {
                int delay=target-(int)clock.ElapsedMilliseconds;
                if(delay>0) await System.Threading.Tasks.Task.Delay(delay);
                if(ticket!=serial || closing) return;
                if(clock.ElapsedMilliseconds>8000) break;
                try {
                    using(var bmp=grab(region)) {
                        if(bmp==null) continue;
                        frames++;
                        int pass=(frames-1)%3;
                        var result=await Task.Run(()=>reader.Recognize(bmp,pass!=0,pass==2));
                        if(ticket!=serial || closing) return;
                        votes.Add(result);
                        if(votes.Repeated) break;
                    }
                } catch(Exception) { errors++; }
            }
            if(ticket!=serial || closing) return;
            Complete(errors>0 && errors>=frames ? "Ошибка захвата или OCR" :
                     frames==0 ? "Нет активного окна РР4" : null);
        }

        void Complete(string reason)
        {
            serial++;
            busy=false;
            pick.Enabled=preview.Enabled=reset.Enabled=true;
            Result result=votes.Winner;
            string detail=reason??votes.Status;
            if(reason!=null && result!=null) detail="Проверить";
            try {
                string usedBait=output.Save(signals,trigger,votes,detail,signalRod,signalGear,signalWater,signalWaterSource);
                if(detail=="Распознано") { accepted++; totalWeight+=result.Grams; }
                else checks++;
                if(embedded) Publish();
                UpdateCounts();
                if(!paused && !closing) SetStatus("Жду сигнал поимки",true);
                Log("№"+signals+"     "+(result==null?"":result.Caption+"     ")+
                    (signalRod==Rod.Unknown?"Удилище не определено":signalRod.Caption)+
                    (usedBait==""?"":"     "+usedBait)+"     "+detail);
                DisplayGear();
            } catch(Exception ex) {
                failed=true;
                poll.Stop();
                pause.Enabled=false;
                SetStatus("Не удалось записать CSV");
                if(!embedded) MessageBox.Show(this,ex.Message,"Ошибка записи",MessageBoxButtons.OK,MessageBoxIcon.Error);
            } finally {
                signalGear=null;
                votes=null;
            }
        }
    }
}
