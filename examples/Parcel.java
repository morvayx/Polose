public final class Parcel {
    static int postage(int grams, boolean express) {
        if (grams <= 0) {
            return 0;
        }

        int cents = grams * 2;
        if (express) {
            cents += 75;
        }
        return cents;
    }

    static String route(int zone) {
        return switch (zone) {
            case 1 -> "Local";
            case 2 -> "Regional";
            case 3 -> "National";
            default -> "International";
        };
    }

    static int stamps(int cents) {
        int count = 0;
        while (cents > 0) {
            count++;
            cents -= 75;
        }
        return count;
    }
}
