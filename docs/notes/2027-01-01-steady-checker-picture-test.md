## Build log

- `each_picture_shows_on_the_model` failed now and then on a busy Mac ("no room: Numbered"): the app re-reads the card's free memory every 250 ms, and a real reading between two frames brought the picture back. The test now sets the reading itself (`set_test_card_reading`), and also checks that the picture comes back with room. Only the test changed.
