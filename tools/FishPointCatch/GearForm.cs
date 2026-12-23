using System;
using System.Drawing;
using System.Windows.Forms;

namespace FishPointCatch
{
    internal sealed class GearForm : Form
    {
        readonly TextBox[] boxes=new TextBox[8];
        public Gear Value { get; private set; }

        public GearForm(Rod rod,Gear current)
        {
            Text="FishPoint Catch   ·   "+rod.Caption;
            BackColor=CatchForm.Bg;
            StartPosition=FormStartPosition.CenterParent;
            AutoScaleDimensions=new SizeF(96,96);
            AutoScaleMode=AutoScaleMode.Dpi;
            FormBorderStyle=FormBorderStyle.FixedDialog;
            MaximizeBox=MinimizeBox=false;
            ClientSize=new Size(604,505);
            var title=CatchForm.Caption(rod.Caption,15,CatchForm.Mint,true);
            title.SetBounds(18,9,565,38);
            var note=CatchForm.Caption("Сохранённые значения заменят авточтение для этого удилища до сброса, паузы или смены журнала. Остальные удилища сохранят свои настройки.",10,CatchForm.Muted);
            note.SetBounds(18,49,566,50);
            Controls.AddRange(new Control[]{title,note});
            string[] labels={"Наживка / приманка","Дип","Оснастка","Катушка","Леска","Поводок","Лидкор","Крючок"};
            var values=(current??new Gear()).Fields;
            for(int i=0;i<boxes.Length;i++) {
                var name=CatchForm.Caption(labels[i],10,CatchForm.White);
                name.SetBounds(18,109+41*i,159,28);
                boxes[i]=new TextBox {Font=new Font("Segoe UI",11),MaxLength=150,Text=values[i],
                    BackColor=CatchForm.Blue,ForeColor=CatchForm.White,BorderStyle=BorderStyle.FixedSingle};
                boxes[i].SetBounds(180,110+41*i,403,28);
                Controls.AddRange(new Control[]{name,boxes[i]});
            }
            var clear=CatchForm.ButtonOf("Сбросить снасть",170);
            var cancel=CatchForm.ButtonOf("Отмена",122);
            var save=CatchForm.ButtonOf("Сохранить",150,true);
            clear.Location=new Point(20,448);
            cancel.Location=new Point(301,448);
            save.Location=new Point(433,448);
            clear.Click+=delegate { Value=null; DialogResult=DialogResult.OK; };
            cancel.DialogResult=DialogResult.Cancel;
            save.Click+=delegate {
                if(boxes[0].Text.Trim().Length==0) {
                    MessageBox.Show(this,"Введите наживку или нажмите «Сбросить снасть» для возврата к авточтению.");
                    return;
                }
                Value=new Gear {Manual=true, Seen=DateTime.Now, Bait=boxes[0].Text.Trim(), Dip=boxes[1].Text.Trim(),
                    Rig=boxes[2].Text.Trim(), Reel=boxes[3].Text.Trim(), Line=boxes[4].Text.Trim(),
                    Leader=boxes[5].Text.Trim(), Leadcore=boxes[6].Text.Trim(), Hook=boxes[7].Text.Trim()};
                DialogResult=DialogResult.OK;
            };
            Controls.AddRange(new Control[]{clear,cancel,save});
            AcceptButton=save;
            CancelButton=cancel;
        }
    }
}
