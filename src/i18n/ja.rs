use super::Text;

pub static TEXT: Text = Text {
    open: "開く…",
    choose_folder_title: "スキャンするフォルダを選択",
    help: "ヘルプ",
    help_title: "lightdisks の使い方",
    menu_bar: "メニューバー",
    menu_bar_tip: "LightDisks を閉じていても、起動ディスクの空き容量をメニューバーに表示します。クリックすると LightDisks が開きます。",
    close: "閉じる",
    language: "言語",
    rescan: "再スキャン",
    rescan_tip: "{} を再スキャン",
    scan_failed: "スキャンに失敗しました: {}",
    rescan_failed: "再スキャンに失敗しました: {}",
    scan_stopped: "スキャンが予期せず停止しました",
    not_watching: "削除を監視できません: {}",
    home_section: "ホームフォルダ",
    home: "ホーム",
    main_disk_section: "メインのハードディスク",
    volumes_section: "マウント可能なすべてのボリューム",
    reading_disk: "ディスクを読み込み中…",
    reading_disks: "ディスクを読み込み中…",
    no_other_volumes: "ほかにマウントされているボリュームはありません",
    choose_folder: "スキャンするフォルダを選択…",
    scan: "スキャン",
    free_of: "空き {} / 全体 {}",
    percent_used: "{}% 使用済み",
    scanning: "{} をスキャン中",
    scan_progress: "{} 項目、{}",
    scan_progress_unreadable: "{} 項目、{}、読み取れない項目 {}",
    cancel: "キャンセル",
    missed_changes: "ディスク上の変更を見逃した可能性があります。再スキャンで更新してください",
    folders: "フォルダ",
    file_types: "ファイルの種類",
    last_used: "最終使用",
    last_used_ago: "最終使用：{}",
    age_month: "過去 1 か月",
    age_half_year: "1〜6 か月",
    age_year: "6〜12 か月",
    age_two_years: "1〜2 年",
    age_older: "2 年以上",
    age_note: "中にある項目が最後に読み込まれたか変更された時期です。macOS は変更後の最初の読み込みしか記録しないため、よく読まれても変更されないファイルは実際より古く見えることがあります。",
    depth: "階層",
    reset_view: "表示をリセット",
    files_item: "（ファイル）",
    up: "上へ",
    disk_free: "{}: 空き {}",
    unreadable: "読み取れない項目 {}",
    total: "合計 {}",
    no_extension: "（拡張子なし）",
    other: "その他",
    hidden: "非表示",
    restore: "戻す",
    restore_all: "すべて戻す",
    building: "{}\n{}\n{}  ·  {} 個のファイル\n変更日: {}",
    open_in_lightphotos: "LightPhotos で開く",
    reveal_in_finder: "Finder に表示",
    finder_failed: "Finder を開けませんでした: {}",
    hide: "非表示にする",
    move_to_trash_menu: "ゴミ箱に入れる…",
    lightphotos_failed: "LightPhotos を開けませんでした: {}",
    trash_title: "ゴミ箱に入れますか？",
    trash_body: "{} がゴミ箱に移動されます。",
    move_to_trash: "ゴミ箱に入れる",
    trash_failed: "ゴミ箱に入れられませんでした: {}",
    district_office: "オフィス（プログラム）",
    district_entertainment: "エンターテインメント（ビデオ、オーディオ）",
    district_gallery: "ギャラリーと公園（画像）",
    district_warehouse: "倉庫（データ、アーカイブ）",
    district_residential: "住宅（テキスト、コード）",
    district_mixed: "複合用途",
    district_note: "建物の種類は、その中で最も多いファイルの種類で決まります。古い建物ほど暗い色になります。\
                    屋根は下のフォルダの色で塗られます。",
    today: "今日",
    day_ago: "{} 日前",
    days_ago: "{} 日前",
    month_ago: "{} か月前",
    months_ago: "{} か月前",
    year_ago: "{} 年前",
    years_ago: "{} 年前",
    help_start_title: "はじめに",
    help_start: "スタート画面のカードをクリックすると、ホームフォルダ、メインのハードディスク、\
                 またはほかのマウント済みボリュームをスキャンします。「スキャンするフォルダを選択…」\
                 またはツールバーの「開く…」で、任意のフォルダをスキャンできます。\
                 スキャン中は「キャンセル」で中止できます。LightDisks は起動時にホームフォルダをスキャンします。「キャンセル」でスタート画面に戻ります。",
    help_views_title: "フォルダとファイルの種類",
    help_views: "「フォルダ」では、各フォルダを使用容量に応じた大きさの四角形で表示し、\
                 サブフォルダをその中に入れ子で表示します。「ファイルの種類」では、\
                 すべてのファイルを拡張子ごとに色分けし、右側の一覧に大きい種類を表示します。",
    help_dims_title: "2D と 3D",
    help_dims: "2D は平面の四角形で表示します。3D ではフォルダを街のように立ち上げます。\
                建物の外観は中にあるファイルの種類を表し、古い建物ほど暗くなります。\
                「階層」スライダで表示するサブフォルダの深さを設定します。\
                3D に切り替えると 1、2D に戻すと 2 になります。LightDisks は最後に使った方を記憶します。",
    help_age_title: "最終使用",
    help_age: "「最終使用」では、フォルダ内の項目が最後に読み込まれたか変更された時期で各フォルダを色分けします。今月は青、2 年以上は赤です。赤いフォルダには長い間誰も触れていないファイルがあります。macOS は変更後の最初の読み込みしか記録しないため、赤は確証ではなく確認の手がかりとしてください。",
    help_moving_title: "移動",
    help_moving: "項目をクリックすると選択されます。フォルダをダブルクリックすると開きます。\
                  「上へ」または上部のパスにあるフォルダ名をクリックすると戻ります。\
                  「ファイルの種類」では、ファイルをダブルクリックすると、\
                  表示中の階層でそのファイルを含むフォルダが開きます。",
    help_camera_title: "3D カメラ",
    help_camera: "ドラッグで街を回転します。Shift キーを押しながらドラッグするか、\
                  中ボタンでドラッグすると移動します。スクロールまたはピンチで拡大・縮小します。\
                  「表示をリセット」でカメラを元に戻します。建物にポインタを重ねると、\
                  サイズ、ファイル数、最終変更日が表示されます。",
    help_hide_title: "非表示",
    help_hide: "フォルダを右クリックして「非表示にする」を選ぶと、マップと合計から除外されます。\
                非表示のフォルダは右下に一覧表示され、「戻す」で元に戻せます。",
    help_trash_title: "ゴミ箱に入れる",
    help_trash: "項目を右クリックして「ゴミ箱に入れる…」を選び、確認するとゴミ箱に移動します。\
                 ほかの方法でディスクから削除されたファイルも、自動的にマップから消えます。",
    help_rescan_title: "再スキャン",
    help_rescan: "「再スキャン」は表示中のフォルダをディスクから読み直します。\
                  非表示にしたフォルダはそのまま保たれます。",
    help_lightphotos_title: "LightPhotos",
    help_lightphotos: "LightPhotos がインストールされている場合、ほとんどが画像のフォルダでは、\
                       右クリックメニューに「LightPhotos で開く」が表示されます。\
                       「フォルダ」表示でそのフォルダの（ファイル）の四角形をダブルクリックしても開きます。",
    help_status_title: "ステータスバー",
    help_status: "下部のバーには、ポインタの下にある項目または選択中の項目のサイズ、\
                  表示全体に占める割合、パスが表示されます。何もない場合は合計が表示されます。\
                  お知らせや読み取れない項目もここに表示され、右端にはディスクの空き容量が表示されます。",
    help_menu_bar_title: "メニューバー",
    help_menu_bar: "ツールバーの「メニューバー」をオンにすると、LightDisks のアイコンと起動ディスクの空き容量がメニューバーに表示されます。1 分ごとに更新され、ログイン時に起動し、LightDisks を閉じても残ります。クリックすると LightDisks が開きます。「メニューバー」をオフにすると消えます。",
};
