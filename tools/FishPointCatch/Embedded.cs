using System;
using System.IO;
using System.Text;
using System.Threading;
using System.Windows.Forms;

namespace FishPointCatch
{
    internal sealed partial class CatchForm
    {
        readonly bool embedded=Array.IndexOf(Environment.GetCommandLineArgs(),"--embedded")>=0;
        readonly string embeddedFolder=Environment.GetEnvironmentVariable("FISHPOINT_SESSIONS");
        bool exitRequested;
        StreamWriter channel;
        string previousMessage;
        readonly System.Windows.Forms.Timer heartbeat=new System.Windows.Forms.Timer {Interval=400};
        protected override bool ShowWithoutActivation { get { return embedded && !IsHandleCreated; } }

        void ConnectParent()
        {
            channel=new StreamWriter(Console.OpenStandardOutput(),new UTF8Encoding(false)) { AutoFlush=true };
            heartbeat.Tick+=delegate { Publish(); };
            heartbeat.Start();
            FormClosed+=delegate { heartbeat.Dispose(); channel.Dispose(); };
            var input=new Thread(new ThreadStart(delegate {
                try {
                    using(var reader=new StreamReader(Console.OpenStandardInput(),Encoding.UTF8)) {
                        string line;
                        while((line=reader.ReadLine())!=null) {
                            if(line=="stop") break;
                            string command=line;
                            BeginInvoke(new Action(delegate { ControlFromParent(command); }));
                        }
                    }
                } catch(IOException) {} catch(InvalidOperationException) {}
                try { BeginInvoke(new Action(Shutdown)); } catch(InvalidOperationException) {}
            }));
            input.IsBackground=true;
            input.Start();
        }

        void Shutdown()
        {
            if(exitRequested) return;
            exitRequested=true;
            foreach(var form in OwnedForms) form.Close();
            Close();
        }

        void ControlFromParent(string command)
        {
            if(closing) return;
            if(command.StartsWith("pass-card\t",StringComparison.Ordinal)) {
                try {
                    using(var image=new System.Drawing.Bitmap(command.Substring("pass-card\t".Length))) {
                        var ocr=new Reader();
                        var message=PassCard.Read(ocr.ReadRows(image),image,ocr);
                        if(message!=null) {
                            channel.WriteLine(message);
                            return;
                        }
                    }
                } catch(Exception) { }
                channel.WriteLine("scan\tstop\tНе удалось прочитать карточку пасса из файла.");
                return;
            }
            if(command=="scan-pass" || command.StartsWith("scan-pass\t",StringComparison.Ordinal) || command=="cancel-scan") {
                if(command=="cancel-scan") EndPassScan("Остановлено");
                else BeginPassScan(command);
                return;
            }
            if(command=="refresh-shared") {
                water.RefreshShared();
                gearTicket++;
                Publish();
                return;
            }
            if(command.StartsWith("learn:",StringComparison.Ordinal)) {
                string[] parts=command.Split(':');
                if(parts.Length!=3) return;
                // Drain recent travel events before attaching a label from the UI.
                if(!paused && !failed) Poll();
                water.Learn(CanLearn ? parts[1] : "",parts[2]);
                gearTicket++;
                Publish();
                return;
            }
            if(command.StartsWith("forget:",StringComparison.Ordinal)) {
                water.Forget(command.Substring(7));
                gearTicket++;
                Publish();
                return;
            }
            if(command=="log-only" || command=="log-and-screen") {
                water.SetLogOnly(command=="log-only");
                gearTicket++;
                nextWater=DateTime.MinValue;
                Publish();
                return;
            }
            if(command.StartsWith("water:",StringComparison.Ordinal)) {
                string slug=command.Substring(6);
                water.Choose(slug=="auto" ? null : slug);
                gearTicket++;
                nextWater=DateTime.MinValue;
                Publish();
                return;
            }
            if(!Enabled) return;
            if(command=="settings") {
                ShowInTaskbar=true;
                Show();
                WindowState=FormWindowState.Normal;
                Activate();
            }
            if(!failed && ((command=="pause" && !paused) || (command=="resume" && paused))) TogglePause();
            if(command=="auto-on" || command=="auto-off") automatic.Checked=command=="auto-on";
            Publish();
        }

        bool CanLearn { get { return !paused && !failed && tail!=null && tail.Ready && lastError==""; } }

        void Publish()
        {
            if(closing || exitRequested) return;
            var gear=equipment.Get(rods.Current);
            string[] fields={failed?"error":paused?"paused":"running",failed && output==null?location.Text:status.Text,
                output==null?"":Path.GetFileName(output.PathName),paused||rods.Current==Rod.Unknown?"":rods.Current.Caption,
                gear==null?"":gear.Bait,gear==null?"":gear.Manual?"Вручную":gear.BaitSource==""?"Окно снасти (OCR)":gear.BaitSource,
                automatic.Checked?"1":"0",gear==null?"":gear.Updated.ToString("HH:mm:ss"),
                (accepted+checks).ToString(),water.Slug,water.Auto?"auto":"manual",water.Source,
                CanLearn ? water.Ticket : "",water.Learned,water.Notice,
                gear==null?"":gear.Line,gear==null || gear.Line==""?"":gear.LineTime.ToString("HH:mm:ss"),
                gear==null || !gear.Manual?"":"Вручную",
                gear==null?"":gear.Model,gear==null?"":gear.Rig,gear==null?"":gear.Reel,
                gear==null?"":gear.Leader,gear==null?"":gear.Leadcore,gear==null?"":gear.Hook,
                gear==null?"":gear.Dip,gear==null || gear.Seen==default(DateTime)?"":gear.Seen.ToString("HH:mm:ss")};
            string message=string.Join("\t",Array.ConvertAll(fields,v=>v.Replace('\t',' ').Replace('\r',' ').Replace('\n',' ')));
            if(previousMessage==message) return;
            previousMessage=message;
            try { channel.WriteLine(message); } catch(IOException) { Shutdown(); }
        }
    }
}
