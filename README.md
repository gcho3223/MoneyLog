# MoneyLog

MoneyLog는 지출을 기록하고, 얼마나 썼는지 확인하는 가계부입니다. Windows와 Mac에서 실행할 수 있습니다.

## 하는 일

- 계좌와 카드별로 날짜, 카테고리, 금액, 메모를 기록합니다.
- 월별 화면에서 하루 지출과 잔액을 봅니다.
- Year analysis에서 월별 지출을 카테고리별 누적 막대와 추이 그래프로 봅니다.
- Hobby와 Utilities에서 해당 지출을 따로 봅니다.
- 예전 엑셀 가계부를 가져올 수 있습니다.
- 장부는 하루에 한 번, 그리고 매달 1일에 백업합니다.

## 저장 위치

장부는 바탕화면의 `가계부/MoneyLog` 폴더에 저장됩니다. 백업은 그 안의 `backups` 폴더에 있습니다.

## 개발

Node.js와 Rust가 필요합니다.

```bash
npm install
npm run tauri dev
```

설치 파일을 만들 때:

```bash
npm run tauri build
```
