use super::Text;

pub static TEXT: Text = Text {
    open: "열기…",
    choose_folder_title: "스캔할 폴더 선택",
    help: "도움말",
    help_title: "lightdisks 사용법",
    menu_bar: "메뉴 막대",
    menu_bar_tip: "LightDisks가 닫혀 있어도 메뉴 막대에 시동 디스크의 사용 가능 공간을 표시합니다. 클릭하면 LightDisks가 열립니다.",
    close: "닫기",
    language: "언어",
    rescan: "다시 스캔",
    rescan_tip: "{} 다시 스캔",
    scan_failed: "스캔 실패: {}",
    rescan_failed: "다시 스캔 실패: {}",
    scan_stopped: "스캔이 예기치 않게 중단되었습니다",
    not_watching: "삭제를 감시할 수 없음: {}",
    home_section: "내 홈 폴더",
    home: "홈",
    main_disk_section: "메인 하드 디스크",
    volumes_section: "마운트 가능한 모든 볼륨",
    reading_disk: "디스크 읽는 중…",
    reading_disks: "디스크 읽는 중…",
    no_other_volumes: "마운트된 다른 볼륨 없음",
    choose_folder: "스캔할 폴더 선택…",
    scan: "스캔",
    free_of: "사용 가능 {} / 전체 {}",
    percent_used: "{}% 사용됨",
    scanning: "{} 스캔 중",
    scan_progress: "항목 {}개, {}",
    scan_progress_unreadable: "항목 {}개, {}, 읽을 수 없음 {}개",
    cancel: "취소",
    missed_changes: "디스크의 일부 변경 사항을 놓쳤을 수 있습니다. 다시 스캔하여 새로 고치십시오",
    folders: "폴더",
    file_types: "파일 유형",
    depth: "깊이",
    reset_view: "보기 재설정",
    files_item: "(파일)",
    up: "위로",
    disk_free: "{}: {} 사용 가능",
    unreadable: "읽을 수 없음 {}개",
    total: "전체 {}",
    no_extension: "(확장자 없음)",
    other: "기타",
    hidden: "가려짐",
    restore: "복원",
    restore_all: "모두 복원",
    building: "{}\n{}\n{}  ·  파일 {}개\n수정: {}",
    open_in_lightphotos: "LightPhotos에서 열기",
    reveal_in_finder: "Finder에서 보기",
    finder_failed: "Finder를 열 수 없음: {}",
    hide: "가리기",
    move_to_trash_menu: "휴지통으로 이동…",
    lightphotos_failed: "LightPhotos를 열 수 없음: {}",
    trash_title: "휴지통으로 이동하겠습니까?",
    trash_body: "{}이(가) 휴지통으로 이동됩니다.",
    move_to_trash: "휴지통으로 이동",
    trash_failed: "휴지통으로 이동할 수 없음: {}",
    district_office: "사무실(프로그램)",
    district_entertainment: "엔터테인먼트(비디오, 오디오)",
    district_gallery: "갤러리 및 공원(이미지)",
    district_warehouse: "창고(데이터, 아카이브)",
    district_residential: "주거(텍스트, 코드)",
    district_mixed: "복합 용도",
    district_note: "건물은 그 안에 가장 많은 파일의 종류를 따릅니다. 오래된 건물일수록 어둡습니다. \
                    지붕은 아래 폴더 색상으로 칠해집니다.",
    today: "오늘",
    day_ago: "{}일 전",
    days_ago: "{}일 전",
    month_ago: "{}개월 전",
    months_ago: "{}개월 전",
    year_ago: "{}년 전",
    years_ago: "{}년 전",
    help_start_title: "시작하기",
    help_start: "시작 화면에서 카드를 클릭하면 홈 폴더, 메인 하드 디스크 또는 마운트된 다른 볼륨을 \
                 스캔합니다. '스캔할 폴더 선택…' 또는 도구 막대의 '열기…'로 원하는 폴더를 스캔할 수 \
                 있습니다. 스캔 중에는 '취소'로 중단할 수 있습니다.",
    help_views_title: "폴더 및 파일 유형",
    help_views: "'폴더'는 각 폴더를 차지하는 공간에 비례한 크기의 상자로 보여 주며, 하위 폴더는 그 \
                 안에 들어 있습니다. '파일 유형'은 모든 파일을 확장자별로 색칠하고, 오른쪽 목록에 \
                 가장 큰 유형을 보여 줍니다.",
    help_dims_title: "2D 및 3D",
    help_dims: "2D는 평면 상자로 그립니다. 3D는 폴더를 도시처럼 세워 올립니다. 건물의 모양은 그 안에 \
                있는 파일의 종류를 나타내며, 오래된 건물일수록 어둡습니다. '깊이' 슬라이더로 표시할 \
                하위 폴더 단계를 정합니다. 3D로 전환하면 1, 2D로 돌아가면 2가 됩니다.",
    help_moving_title: "이동하기",
    help_moving: "항목을 클릭하면 선택됩니다. 폴더를 이중 클릭하면 열립니다. '위로' 또는 상단 경로의 \
                  폴더를 클릭하면 돌아갑니다. '파일 유형'에서 파일을 이중 클릭하면 현재 보기에서 그 \
                  파일이 들어 있는 폴더가 열립니다.",
    help_camera_title: "3D 카메라",
    help_camera: "드래그하여 도시를 회전합니다. Shift를 누른 채 드래그하거나 가운데 버튼으로 드래그하면 \
                  이동합니다. 스크롤하거나 핀치하여 확대/축소합니다. '보기 재설정'은 카메라를 \
                  되돌립니다. 건물 위에 포인터를 올리면 크기, 파일 수, 마지막 수정 시기가 표시됩니다.",
    help_hide_title: "가리기",
    help_hide: "폴더를 오른쪽 클릭하고 '가리기'를 선택하면 지도와 합계에서 제외됩니다. 가려진 폴더는 \
                오른쪽 아래에 나열되며, '복원'으로 되돌릴 수 있습니다.",
    help_trash_title: "휴지통으로 이동",
    help_trash: "항목을 오른쪽 클릭하고 '휴지통으로 이동…'을 선택한 뒤 확인하면 휴지통으로 \
                 이동합니다. 다른 방법으로 디스크에서 삭제된 파일도 지도에서 자동으로 사라집니다.",
    help_rescan_title: "다시 스캔",
    help_rescan: "'다시 스캔'은 현재 보기의 폴더를 디스크에서 다시 읽으며, 가린 폴더는 그대로 \
                  유지됩니다.",
    help_lightphotos_title: "LightPhotos",
    help_lightphotos: "LightPhotos가 설치되어 있으면, 대부분 이미지로 된 폴더의 오른쪽 클릭 메뉴에 \
                       'LightPhotos에서 열기'가 나타납니다. '폴더' 보기에서 그런 폴더의 (파일) 상자를 \
                       이중 클릭해도 열립니다.",
    help_status_title: "상태 막대",
    help_status: "하단 막대에는 포인터 아래 항목이나 선택한 항목의 크기, 보기에서 차지하는 비율, \
                  경로가 표시되며, 없으면 합계가 표시됩니다. 알림과 읽을 수 없는 항목도 여기에 \
                  표시되고, 오른쪽에는 디스크의 사용 가능 공간이 표시됩니다.",
    help_menu_bar_title: "메뉴 막대",
    help_menu_bar: "도구 막대의 메뉴 막대를 켜면 메뉴 막대에 LightDisks 아이콘과 시동 디스크의 사용 가능 공간이 표시됩니다. 1분마다 갱신되고, 로그인할 때 시작되며, LightDisks를 닫아도 남아 있습니다. 클릭하면 LightDisks가 열립니다. 메뉴 막대를 끄면 사라집니다.",
};
