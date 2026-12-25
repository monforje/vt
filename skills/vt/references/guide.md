# Руководство из снимков

`vt guide flow.yaml -o guide.pdf --scale 2` проходит сценарий. Для последующей сборки сохрани ID прогона.

```yaml
steps:
  - goto: /order
  - shot:
      out: order.png
      anchors: {launch: '#submit', comment: '#comment'}
      crop_around: main
      pad: 20
  - shot: {out: details.png, selector: '#details'}
```

В `shots[].anchors` находятся `x, y, w, h` в пикселях готового файла относительно левого верхнего угла. Масштаб, прокрутка и обрезка уже учтены. Пропущенные точки ищи в `warnings`. Для рамок на самом снимке служит `highlight: ['#submit']`.

Для повторной сборки опиши `layout.yaml` и выполни `vt guide build layout.yaml --from-run RUN_ID -o manual.html` или выбери PDF. Никакие шаги сценария не запускаются.

```yaml
title: Работа с заказом
toc: true
pages:
  - role: Менеджер
    title: Проверьте заказ
    warning: После отправки изменить заказ нельзя.
    shots:
      - {file: order.png, markers: [comment, launch], caption: '1. Введите комментарий. 2. Подтвердите.'}
      - details.png
  - role: Получатель
    title: Изучите состав
    shots: [{file: details.png, caption: Сверьте количество.}]
```

`vt img batch crops.yaml` вырезает области в пикселях. Все пути считаются от рабочего каталога. Выходные файлы должны быть новыми.

```yaml
crops:
  - {file: order.png, out: header.png, x: 0, y: 0, w: 320, h: 40}
  - {file: details.png, out: row.png, x: 0, y: 80, w: 240, h: 60}
```
