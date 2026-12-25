Add-Type -AssemblyName System.Windows.Forms, System.Drawing
[Windows.Forms.Application]::EnableVisualStyles()
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$form = New-Object Windows.Forms.Form -Property @{
    Text = 'GostKit'; AutoScaleMode = 'Dpi'; FormBorderStyle = 'FixedDialog'
    MaximizeBox = $false; MinimizeBox = $false; TopMost = $true; StartPosition = 'Manual'
    ClientSize = New-Object Drawing.Size(380, 160); BackColor = [Drawing.Color]::White
    Font = New-Object Drawing.Font('Segoe UI', 10)
}
$area = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
$form.Location = New-Object Drawing.Point(($area.Right - $form.Width - 16), ($area.Bottom - $form.Height - 16))
$label = New-Object Windows.Forms.Label -Property @{
    Text = $env:GOSTKIT_TEXT; Location = '16,16'; Size = '348,90'
}
$form.Controls.Add($label)
$right = 364
foreach ($button in @(@($env:GOSTKIT_CANCEL, 'Cancel'), @($env:GOSTKIT_ACCEPT, 'OK'))) {
    if (-not $button[0]) { continue }
    $right -= 110
    $control = New-Object Windows.Forms.Button -Property @{
        Text = $button[0]; DialogResult = $button[1]; Size = '104,30'
        Location = New-Object Drawing.Point($right, 116); FlatStyle = 'System'
    }
    $form.Controls.Add($control)
    if ($button[1] -eq 'OK') { $form.AcceptButton = $control; $form.ActiveControl = $control } else { $form.CancelButton = $control }
    $right -= 8
}
# Только для пробы: снять окно в файл и нажать первую кнопку.
if ($env:GOSTKIT_SHOT) {
    $form.Add_Shown({
        $form.Refresh()
        $picture = New-Object Drawing.Bitmap($form.Width, $form.Height)
        $form.DrawToBitmap($picture, (New-Object Drawing.Rectangle(0, 0, $form.Width, $form.Height)))
        $number = @(Get-ChildItem $env:GOSTKIT_SHOT -Filter *.png).Count + 1
        $picture.Save((Join-Path $env:GOSTKIT_SHOT "$number.png"))
        $form.DialogResult = 'OK'
    })
}
if ($form.ShowDialog() -eq 'OK') { 'yes' }
